use crate::{Config, Fields, Page, Places, ReadForms};
use std::{
  collections::{BTreeMap, BTreeSet, HashMap},
  sync::atomic::{AtomicUsize, Ordering},
};
use surface_view::{
  Fault, Files, Pos,
  expr::Expr,
  ir::{Ir, Part, Plan},
  plan::{self, Set},
};

pub struct Checked {
  pub plans: Vec<Plan>,
  pub texts: Vec<Plan>,
  pub letters: BTreeMap<String, String>,
  pub css: String,
  pub(crate) styles: surface_view::css::Styles,
  pub notes: Vec<Fault>,
  pub files: Files,
  pub assets: BTreeMap<String, String>,
  pub types: BTreeMap<String, String>,
}

pub fn files(c: &Config, p: &Places) -> Result<Files, Vec<Fault>> {
  let mut all = Files::load(&c.sources.iter().map(|s| p.at(s)).collect::<Vec<_>>())?;
  if c.examples {
    crate::guide::examples(&mut all)
  }
  Ok(all)
}
pub fn modules(c: &Config) -> Vec<String> {
  c.modules
    .always
    .iter()
    .chain(&c.modules.wanted)
    .chain(c.modules.kinds.values().flatten())
    .cloned()
    .collect::<BTreeSet<_>>()
    .into_iter()
    .collect()
}

pub fn check(c: &Config, p: &Places, pages: &[Page]) -> Result<Checked, Vec<Fault>> {
  these(c, files(c, p)?, pages)
}
pub fn lean(c: &Config, _pages: &[Page], mut b: Checked) -> Result<Checked, Vec<Fault>> {
  if !c.themes.is_empty() {
    return Ok(b);
  }
  let mut used: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
  for (n, f) in &b.files.0 {
    if n.ends_with(".svg") && String::from_utf8_lossy(&f.bytes).contains("<symbol") {
      used.entry(n.clone()).or_default();
    }
  }
  for (file, name) in b.plans.iter().chain(&b.texts).flat_map(|p| &p.symbols) {
    used.entry(file.clone()).or_default().insert(name.clone());
  }
  let mut raw = vec![];
  for (n, names) in &used {
    let f = b.files.0.get_mut(n).expect("a plan names files that were read");
    let next = surface_view::trimmed(&String::from_utf8_lossy(&f.bytes), names).into_bytes();
    if next != f.bytes {
      let old = b.assets.get(n).cloned().unwrap_or_else(|| surface_view::hashed(n, &f.bytes));
      let new = surface_view::hashed(n, &next);
      f.bytes = next;
      b.assets.insert(n.clone(), new.clone());
      if old != new {
        raw.push((format!("/assets/{old}"), format!("/assets/{new}")));
      }
    }
  }
  if raw.is_empty() {
    return Ok(b);
  }
  let esc: Vec<(String, String)> = raw.iter().map(|(a, b)| (esc_attr(a), esc_attr(b))).collect();
  for p in b.plans.iter_mut().chain(&mut b.texts) {
    rewrite_plan(p, &raw, &esc);
  }
  replace_all(&mut b.css, &raw);
  Ok(b)
}
pub fn without_each(b: &Checked) -> BTreeMap<String, String> {
  let web: Vec<&Plan> = b.plans.iter().filter(|p| !b.letters.contains_key(&p.name)).collect();
  let sets: Vec<(BTreeSet<&str>, BTreeSet<&str>)> = web
    .iter()
    .map(|p| {
      (
        p.comps.iter().map(String::as_str).filter(|c| b.styles.sheets.contains_key(*c)).collect(),
        p.utils.iter().map(String::as_str).collect(),
      )
    })
    .collect();
  let mut comps: HashMap<&str, usize> = HashMap::new();
  let mut utils: HashMap<&str, usize> = HashMap::new();
  for (cs, us) in &sets {
    for &c in cs {
      *comps.entry(c).or_default() += 1;
    }
    for &u in us {
      *utils.entry(u).or_default() += 1;
    }
  }
  let unique: Vec<usize> = sets
    .iter()
    .enumerate()
    .filter_map(|(i, (cs, us))| (cs.iter().any(|c| comps[c] == 1) || us.iter().any(|u| utils[u] == 1)).then_some(i))
    .collect();
  let one = |i: usize| {
    let (cs, us) = &sets[i];
    let kept_comps: BTreeSet<String> = comps.iter().filter(|&(c, &n)| n > 1 || !cs.contains(c)).map(|(&c, _)| c.to_string()).collect();
    let kept_utils: BTreeSet<String> = utils.iter().filter(|&(u, &n)| n > 1 || !us.contains(u)).map(|(&u, _)| u.to_string()).collect();
    (web[i].name.clone(), b.styles.bundle(&kept_comps, &kept_utils, &b.assets))
  };
  if unique.len() <= 1 {
    return unique.into_iter().map(one).collect();
  }
  let next = AtomicUsize::new(0);
  let workers = unique.len().min(std::thread::available_parallelism().map_or(4, |n| n.get()));
  std::thread::scope(|s| {
    let tasks: Vec<_> = (0..workers)
      .map(|_| {
        s.spawn(|| {
          let mut part = vec![];
          loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            let Some(&i) = unique.get(k) else { break };
            part.push(one(i));
          }
          part
        })
      })
      .collect();
    tasks.into_iter().flat_map(|t| t.join().expect("bundling css does not panic")).collect()
  })
}

fn esc_attr(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  for c in s.chars() {
    match c {
      '&' => out.push_str("&amp;"),
      '<' => out.push_str("&lt;"),
      '>' => out.push_str("&gt;"),
      '"' => out.push_str("&quot;"),
      c => out.push(c),
    }
  }
  out
}

fn replace_all(s: &mut String, pairs: &[(String, String)]) {
  for (from, to) in pairs {
    if s.contains(from.as_str()) {
      *s = s.replace(from.as_str(), to);
    }
  }
}

fn rewrite_expr(e: &mut Expr, pairs: &[(String, String)]) {
  match e {
    Expr::Str(s) => replace_all(s, pairs),
    Expr::Int(_) | Expr::Bool(_) | Expr::Path(_) => {}
    Expr::Not(a) | Expr::As(a, _) | Expr::Show(a, _) => rewrite_expr(a, pairs),
    Expr::Bin(_, a, b) => {
      rewrite_expr(a, pairs);
      rewrite_expr(b, pairs);
    }
    Expr::Cond(a, b, c) => {
      rewrite_expr(a, pairs);
      rewrite_expr(b, pairs);
      rewrite_expr(c, pairs);
    }
    Expr::Call(a, _, v) => {
      rewrite_expr(a, pairs);
      v.iter_mut().for_each(|x| rewrite_expr(x, pairs));
    }
    Expr::Concat(v) => v.iter_mut().for_each(|x| rewrite_expr(x, pairs)),
  }
}

fn rewrite_ir(ir: &mut [Ir], raw: &[(String, String)], esc: &[(String, String)]) {
  for n in ir {
    match n {
      Ir::Raw(s) => replace_all(s, esc),
      Ir::Attr(_, e) => rewrite_expr(e, raw),
      Ir::El(t) => {
        for (_, v) in &mut t.plain {
          if let Some(s) = v {
            replace_all(s, raw);
          }
        }
        for (_, e, _) in &mut t.attrs {
          rewrite_expr(e, raw);
        }
        rewrite_ir(&mut t.kids, raw, esc);
      }
      Ir::Group(_, _, kids) => rewrite_ir(kids, raw, esc),
      Ir::Text(_) | Ir::Print(_) | Ir::Drawn(_) => {}
    }
  }
}

fn rewrite_plan(p: &mut Plan, raw: &[(String, String)], esc: &[(String, String)]) {
  rewrite_ir(&mut p.ir, raw, esc);
  for (part, _) in &mut p.parts {
    if let Part::Attr(_, e) = part {
      rewrite_expr(e, raw);
    }
  }
}
pub fn whole(c: &Config, p: &Places, pages: &[Page], forms: Option<ReadForms>) -> Result<Checked, Vec<Fault>> {
  let mut b = check(c, p, pages);
  let Some(read) = forms else { return b };
  match (&mut b, read()) {
    (Err(f), Err(g)) => f.extend(g),
    (Ok(b), g) => name(b, g)?,
    _ => {}
  }
  b
}
pub fn these(c: &Config, files: Files, pages: &[Page]) -> Result<Checked, Vec<Fault>> {
  match drawn(c, &files, pages) {
    Ok(b) => Ok(Checked { notes: files.locate(b.notes), files, ..b }),
    Err(f) => Err(files.locate(f)),
  }
}

fn drawn(c: &Config, files: &Files, pages: &[Page]) -> Result<Checked, Vec<Fault>> {
  let set = Set::read(files, &modules(c))?;
  let (mut plans, mut texts, mut letters, mut bad) = (vec![], vec![], BTreeMap::new(), vec![]);
  for page in pages {
    match set.plan(&page.name, &page.ty) {
      Ok(p) => {
        if page.letter {
          match letter(&set, &p) {
            Ok(css) => {
              letters.insert(p.name.clone(), css);
            }
            Err(f) => bad.push(f),
          }
        }
        if page.shared && p.reads.contains("now") {
          bad.push(Fault::new(
            &p.file,
            Pos::START,
            "reader",
            "this page is shared, and it prints how long ago something was".into(),
            Some("print the date, or do not share the page".into()),
          ))
        }
        if page.shared && c.reader.follow && p.reads.contains("zone") {
          bad.push(Fault::new(
            &p.file,
            Pos::START,
            "reader",
            "this page is shared, and it prints a time in the reader's time zone".into(),
            Some("set reader.follow to false, or do not share the page".into()),
          ))
        }
        plans.push(p)
      }
      Err(f) => bad.extend(f),
    }
    if set.has_text(&page.name) {
      match set.text(&page.name, &page.ty) {
        Ok(p) => {
          if let Some(h) = plans.iter().find(|h| h.name == page.name) {
            bad.extend(plan::agree(h, &p))
          }
          texts.push(p)
        }
        Err(f) => bad.extend(f),
      }
    }
  }
  if bad.is_empty() {
    bad.extend(plan::styles(&set, &plans))
  }
  if !bad.is_empty() {
    let mut told = BTreeSet::new();
    bad.retain(|f| told.insert(f.to_string()));
    return Err(bad);
  }
  let read = || plans.iter().filter(|p| !letters.contains_key(&p.name));
  let css = set.css.bundle(&read().flat_map(|p| p.comps.clone()).collect(), &read().flat_map(|p| p.utils.clone()).collect(), &set.assets);
  let notes = set.css.notes().into_iter().chain(plans.iter().flat_map(|p| p.notes.clone())).collect();
  Ok(Checked {
    plans,
    texts,
    letters,
    css,
    styles: set.css,
    notes,
    files: Files::default(),
    assets: set.assets,
    types: pages.iter().map(|p| (p.name.to_string(), p.mark())).collect(),
  })
}

fn letter(set: &Set, p: &Plan) -> Result<String, Fault> {
  let refuse = |text: String, help: &str| Fault::new(&p.file, Pos::START, "letter", text, Some(help.into()));
  if let Some(n) = p.islands.first() {
    return Err(refuse(format!("this is a letter, and `{n}` needs a script"), "use parts that work without one"));
  }
  if !p.live.is_empty() || !p.sends.is_empty() {
    return Err(refuse("this is a letter, and a mail program does not send a form".into(), "link to the page that has it"));
  }
  if let Some((file, n)) = p.symbols.first() {
    return Err(refuse(
      format!("this is a letter, and it draws `{n}` from {file}, which a mail program will not fetch"),
      "say it in words",
    ));
  }
  set
    .css
    .letter(&p.comps.iter().cloned().collect(), &p.utils.iter().cloned().collect())
    .map_err(|e| refuse(e, "a letter's styles use the app's tokens and plain values"))
}

const ANY: &str = "*";
pub fn name(b: &mut Checked, given: Result<Fields, Vec<Fault>>) -> Result<(), Vec<Fault>> {
  let mut bad = vec![];
  for (view, names) in given? {
    let forms: Vec<_> =
      b.plans.iter_mut().filter(|p| p.name == view).flat_map(|p| &mut p.sends).filter(|s| s.fields.contains_key(ANY)).collect();
    if forms.is_empty() {
      bad.push(Fault::new(
        view,
        Pos::START,
        "form",
        format!("`forms` lists fields for {view}, and no form there takes a field's name from data"),
        None,
      ))
    }
    for s in forms {
      if !names.is_empty() {
        s.fields.remove(ANY);
        for n in &names {
          s.fields.entry(n.clone()).or_insert(false);
        }
      }
    }
  }
  if bad.is_empty() { Ok(()) } else { Err(bad) }
}
pub fn unnamed(b: &Checked) -> Vec<&str> {
  b.plans
    .iter()
    .flat_map(|p| &p.sends)
    .filter(|s| s.fields.contains_key(ANY))
    .map(|s| s.action.as_str())
    .collect::<BTreeSet<_>>()
    .into_iter()
    .collect()
}
pub fn list(f: &[Fault]) -> String {
  f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;
  use surface_view::{Model, Shape, Ty};

  struct Timed;
  impl Model for Timed {
    fn ty() -> Ty {
      Ty::Struct(Shape { name: "Timed".into(), fields: vec![("when".into(), Ty::Moment)], blank: json!({"when": 0}) })
    }
  }

  #[test]
  fn shared_pages_refuse_reader_time_zone_when_follow_is_on() {
    let files = Files::given([("home.view.html".into(), "<p>{when}</p>".into())]);
    let pages = [crate::page::<Timed>("home").shared()];
    let cfg = |follow: bool| -> Config {
      serde_json::from_value(json!({
        "sources": [],
        "modules": {"always": [], "wanted": []},
        "reader": {"language": "en-AU", "zone": "UTC", "follow": follow}
      }))
      .unwrap()
    };
    assert!(these(&cfg(false), files.clone(), &pages).is_ok());
    let err = these(&cfg(true), files, &pages).err().expect("shared page with follow should fail");
    assert!(list(&err).contains("time zone"), "{}", list(&err));
  }
  struct WithIcon;
  impl Model for WithIcon {
    fn ty() -> Ty {
      let icon = Ty::Enum("Icon".into(), vec!["a".into()]);
      Ty::Struct(Shape {
        name: "WithIcon".into(),
        fields: vec![("icon".into(), icon.clone()), ("live_icon".into(), icon)],
        blank: json!({"icon": "a", "live_icon": "a"}),
      })
    }
  }

  struct Empty;
  impl Model for Empty {
    fn ty() -> Ty {
      Ty::Struct(Shape { name: "Empty".into(), fields: vec![], blank: json!({}) })
    }
  }

  #[test]
  fn lean_rewrites_pruned_svg_urls_like_a_fresh_check() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><symbol id="a"></symbol><symbol id="unused"></symbol></svg>"#;
    let view = r#"<div class="mark"><svg><use href="/assets/icons.svg#a"></use></svg><svg><use href="/assets/icons.svg#{icon}"></use></svg><div live="live_icon"><svg><use href="/assets/icons.svg#{live_icon}"></use></svg><svg><use href="/assets/icons.svg#a" if="live_icon == 'a'"></use></svg></div></div>"#;
    let css = r#".mark { background-image: url("/assets/icons.svg"); }"#;
    let files = Files::given([("icons.svg".into(), svg.into()), ("home.view.html".into(), view.into()), ("home.css".into(), css.into())]);
    let pages = [crate::page::<WithIcon>("home")];
    let cfg: Config = serde_json::from_value(json!({
      "sources": [],
      "modules": {"always": [], "wanted": ["live"]},
      "reader": {"language": "en-AU", "zone": "UTC", "follow": false}
    }))
    .unwrap();
    let initial = these(&cfg, files, &pages).unwrap();
    let old_asset = initial.assets["icons.svg"].clone();
    let leaned = lean(&cfg, &pages, initial).unwrap();
    let fresh = these(&cfg, leaned.files.clone(), &pages).unwrap();
    assert_ne!(leaned.assets["icons.svg"], old_asset);
    assert_eq!(leaned.assets, fresh.assets);
    assert_eq!(leaned.css, fresh.css);
    assert_eq!(serde_json::to_vec(&leaned.plans).unwrap(), serde_json::to_vec(&fresh.plans).unwrap());
    assert_eq!(surface_view::script::module(&leaned.plans[0]), surface_view::script::module(&fresh.plans[0]));
  }

  #[test]
  fn without_each_skips_pages_with_no_unique_styles() {
    let files = Files::given([
      ("card.view.html".into(), r#"<part name="Card"><div class="box"><children/></div></part>"#.into()),
      ("card.css".into(), ".box { display: block; }".into()),
      ("shared_a.view.html".into(), r#"<Card><div class="flex">a</div></Card>"#.into()),
      ("shared_b.view.html".into(), r#"<Card><div class="flex">b</div></Card>"#.into()),
      ("unique_only.view.html".into(), r#"<div class="only"><span class="only">u</span></div>"#.into()),
      ("unique_only.css".into(), ".only { display: grid; }".into()),
    ]);
    let pages = [crate::page::<Empty>("shared_a"), crate::page::<Empty>("shared_b"), crate::page::<Empty>("unique_only")];
    let cfg: Config = serde_json::from_value(json!({
      "sources": [],
      "modules": {"always": [], "wanted": []},
      "reader": {"language": "en-AU", "zone": "UTC", "follow": false}
    }))
    .unwrap();
    let checked = these(&cfg, files, &pages).unwrap();
    let without = without_each(&checked);
    assert_eq!(without.keys().cloned().collect::<Vec<_>>(), vec!["unique_only"]);
    assert!(checked.css.contains("unique_only_only"));
    assert!(!without["unique_only"].contains("unique_only_only"));
  }
}
