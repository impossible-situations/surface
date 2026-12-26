use std::{
  collections::{BTreeMap, BTreeSet},
  path::PathBuf,
};
use surface_view::{
  FACES, Fault, Files, LAYERED, Pos, Ty, View, css, digest,
  ir::Plan,
  kept::{self, Kept},
  plan::{self, Set},
  reader::Reader,
  render::{self, Stopped},
};

#[derive(Clone, Default)]
pub struct Offer {
  pub parts: Vec<PathBuf>,
  pub assets: BTreeMap<String, String>,
  pub modules: Vec<String>,
}

pub struct Theme {
  pub html: Plan,
  pub text: Option<Plan>,
  pub css: String,
  pub id: String,
  ty: Ty,
}

pub struct ThemePages {
  pages: BTreeMap<String, Theme>,
  css: String,
  id: String,
}

const WORK: u64 = 100_000;
const MOST_BYTES: usize = 256 * 1024;

struct Built {
  page: String,
  html: Plan,
  text: Option<Plan>,
  ty: Ty,
}

struct Prepared {
  set: Set,
  id: String,
  pages: Vec<Built>,
}

fn prepare(mut files: Files, offer: &Offer, own: Vec<(String, String)>, pages: &[&str]) -> Result<Prepared, Vec<Fault>> {
  let Offer { assets, modules, .. } = offer;
  let refuse = |file: &str, text: String, help: &str| vec![Fault::new(file, Pos::START, "theme", text, Some(help.into()))];
  if own.iter().fold(0usize, |acc, (n, t)| acc.saturating_add(n.len()).saturating_add(t.len())) > MOST_BYTES {
    return Err(refuse("theme.json", "a theme exceeds the size limit".into(), "keep the theme's files under 256 KiB"));
  }
  if let Some((n, _)) = own.iter().find(|(n, _)| {
    let low = n.to_ascii_lowercase();
    [".ts", ".js", ".mjs", ".cjs", ".mts", ".cts"].iter().any(|ext| low.ends_with(ext))
  }) {
    return Err(refuse(n, "a theme cannot bring a script".into(), "use the parts it is given for behaviour"));
  }
  if let Some((n, _)) = own.iter().find(|(n, _)| {
    let low = n.to_ascii_lowercase();
    let leaf = low.rsplit([':', '/', '\\']).next().unwrap_or(&low);
    LAYERED.contains(&leaf) || leaf == FACES
  }) {
    return Err(refuse(n, "a theme cannot bring layered styles".into(), "set tokens in tokens.json and style your views"));
  }
  if let Some((n, _)) = own.iter().find(|(n, text)| {
    n.to_ascii_lowercase().ends_with(".css") && {
      let low = normalize_css(text);
      ["@import", "@font-face", "url(", "image-set(", "src("].iter().any(|bad| low.contains(bad))
    }
  }) {
    return Err(refuse(n, "a theme's styles cannot fetch external resources".into(), "use plain CSS values and tokens"));
  }
  let written = own
    .iter()
    .find(|(n, _)| n == "theme.json")
    .and_then(|(_, t)| serde_json::from_str::<serde_json::Value>(t).ok()?["language"].as_u64())
    .ok_or_else(|| {
      refuse(
        "theme.json",
        "it does not say which version of the view language this theme is written in".into(),
        &format!("add theme.json with {{\"language\": {}}}", surface_view::LANGUAGE),
      )
    })?;
  if written > surface_view::LANGUAGE {
    return Err(refuse(
      "theme.json",
      format!("this theme is written in version {written} of the view language, and this program reads up to {}", surface_view::LANGUAGE),
      "update the program before the theme",
    ));
  }
  let mut schemas = Vec::with_capacity(pages.len());
  for &page in pages {
    let schema = own
      .iter()
      .find(|(n, _)| *n == format!("{page}.schema.json"))
      .or_else(|| own.iter().find(|(n, _)| n == "schema.json"))
      .ok_or_else(|| refuse("schema.json", "there is no schema.json".into(), "it says what the page is given"))?;
    let ty = serde_json::from_str(&schema.1)
      .map_err(|e| e.to_string())
      .and_then(|v| Ty::read("page", &v))
      .map_err(|e| refuse(&schema.0, e, "a type is text, number, bool, moment, money, a list of choices, [{…}] or {…}"))?;
    schemas.push((page, ty));
  }
  let mut id_src: String = own.iter().map(|(n, t)| format!("{n}\n{t}\n")).collect();
  for page in pages {
    id_src.push_str(page);
    id_src.push('\0');
  }
  let id = digest(id_src.as_bytes());
  let tokens = own
    .iter()
    .find(|(n, _)| n == "tokens.json")
    .map(|(_, t)| {
      serde_json::from_str::<BTreeMap<String, String>>(t)
        .map_err(|e| refuse("tokens.json", e.to_string(), "it holds a token's name and its value"))
    })
    .transpose()?
    .unwrap_or_default();
  let known: String = files.layers("tokens.css").iter().map(|n| files.text(n)).collect();
  for (n, v) in &tokens {
    if !n.starts_with("brand-") && !known.contains(&format!("--{n}:")) {
      return Err(refuse(
        "tokens.json",
        format!("there is no token `{n}`"),
        "a theme sets the tokens there are, and names its own `brand-…`",
      ));
    }
    if !n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
      return Err(refuse("tokens.json", format!("`{n}` is not a name"), "use small letters, numbers and hyphens"));
    }
    let low = v.to_ascii_lowercase();
    if v.contains([';', '{', '}', '\\', '<', '\r', '\n'])
      || low.contains("url(")
      || low.contains("image-set(")
      || low.contains("src(")
      || low.contains("@import")
      || v.contains("/*")
    {
      return Err(refuse("tokens.json", format!("`{n}` holds more than a value"), "write one CSS value"));
    }
  }
  let brought: Vec<String> = own.iter().map(|(n, _)| n.clone()).collect();
  files.0.extend(Files::given(own.into_iter().filter(|(n, _)| !n.ends_with(".json"))).0);
  if !tokens.is_empty() {
    let set_here: String = tokens.iter().map(|(n, v)| format!("  --{n}: {v};\n")).collect();
    files.0.extend(Files::given([(css::BRAND.to_string(), format!(":root {{\n{set_here}}}\n"))]).0);
  }
  let mut set = Set::read(&files, modules)?;
  for (name, real) in &mut set.assets {
    if let Some(served) = assets.get(name).filter(|_| !brought.contains(name)) {
      real.clone_from(served)
    }
  }
  let mut built = Vec::with_capacity(schemas.len());
  for (page, ty) in schemas {
    let html = set.plan(page, &ty)?;
    let text = if set.has_text(page) { Some(set.text(page, &ty)?) } else { None };
    let bad: Vec<Fault> = text.iter().flat_map(|t| plan::agree(&html, t)).collect();
    if !bad.is_empty() {
      return Err(bad);
    }
    built.push(Built { page: page.to_string(), html, text, ty });
  }
  Ok(Prepared { set, id, pages: built })
}

fn compile(files: Files, offer: &Offer, own: Vec<(String, String)>, page: &str, bundle_css: bool) -> Result<Theme, Vec<Fault>> {
  let Prepared { set, id, mut pages } = prepare(files, offer, own, &[page])?;
  let Built { html, text, ty, .. } = pages.pop().unwrap();
  let css = if bundle_css {
    set.css.bundle(&html.comps.iter().cloned().collect(), &html.utils.iter().cloned().collect(), &set.assets)
  } else {
    String::new()
  };
  let html = html.placed(&|n| offer.assets.get(&format!("{n}.js")).map(|f| format!("/assets/{f}")));
  Ok(Theme { html, text, css, id, ty })
}

impl ThemePages {
  pub fn over(files: Files, offer: &Offer, own: Vec<(String, String)>, pages: &[&str]) -> Result<ThemePages, Vec<Fault>> {
    let Prepared { set, id, pages: built } = prepare(files, offer, own, pages)?;
    let (mut comps, mut utils) = (BTreeSet::new(), BTreeSet::new());
    for b in &built {
      comps.extend(b.html.comps.iter().cloned());
      utils.extend(b.html.utils.iter().cloned());
    }
    let css = set.css.bundle(&comps, &utils, &set.assets);
    let place = |n: &str| offer.assets.get(&format!("{n}.js")).map(|f| format!("/assets/{f}"));
    let pages = built
      .into_iter()
      .map(|b| (b.page, Theme { html: b.html.placed(&place), text: b.text, css: String::new(), id: id.clone(), ty: b.ty }))
      .collect();
    Ok(ThemePages { pages, css, id })
  }
  pub fn get(&self, page: &str) -> Option<&Theme> {
    self.pages.get(page)
  }
  pub fn css(&self) -> &str {
    &self.css
  }
  pub fn id(&self) -> &str {
    &self.id
  }
}

impl Theme {
  pub fn read(offer: &Offer, own: Vec<(String, String)>, page: &str) -> Result<Theme, Vec<Fault>> {
    Theme::over(Files::load(&offer.parts)?, offer, own, page)
  }
  pub fn over(files: Files, offer: &Offer, own: Vec<(String, String)>, page: &str) -> Result<Theme, Vec<Fault>> {
    compile(files, offer, own, page, true)
  }
  pub fn markup(files: Files, offer: &Offer, own: Vec<(String, String)>, page: &str) -> Result<Theme, Vec<Fault>> {
    compile(files, offer, own, page, false)
  }
  pub fn pages(offer: &Offer, own: Vec<(String, String)>, pages: &[&str]) -> Result<ThemePages, Vec<Fault>> {
    ThemePages::over(Files::load(&offer.parts)?, offer, own, pages)
  }
  pub(crate) fn at(offer: &Offer, dir: &str, page: &str) -> Result<Theme, Vec<Fault>> {
    let own = folder(dir).map_err(|e| vec![Fault::new(dir, Pos::START, "theme", e, None)])?;
    Theme::read(offer, own, page).map_err(|f| f.into_iter().map(|f| Fault { file: format!("{dir}/{}", f.file), ..f }).collect())
  }
  pub fn all(offer: &Offer, dir: &str, page: &str) -> Result<(usize, Vec<Vec<Fault>>), String> {
    let mut dirs: Vec<PathBuf> =
      std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?.flatten().map(|f| f.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    let bad: Vec<_> = dirs.iter().filter_map(|d| Theme::at(offer, &d.display().to_string(), page).err()).collect();
    Ok((dirs.len() - bad.len(), bad))
  }
  pub fn keep(&self, data: &serde_json::Value, reader: &Reader) -> Result<Kept, Stopped> {
    kept::keep(&self.html, data, reader, WORK)
  }
  pub fn holds(&self, data: &serde_json::Value) -> bool {
    self.ty.holds(data)
  }
  pub fn page(&self, data: &serde_json::Value, reader: &Reader) -> Result<String, Stopped> {
    render::within(&self.html, data, reader, WORK)
  }
  pub fn view(&self, data: &serde_json::Value, reader: &Reader) -> Result<View, Stopped> {
    self.page(data, reader).map(|html| View::kept(&html))
  }
  pub fn markdown(&self, data: &serde_json::Value, reader: &Reader) -> Option<Result<String, Stopped>> {
    self.text.as_ref().map(|t| render::within(t, data, reader, WORK))
  }
}

pub fn folder(dir: &str) -> Result<Vec<(String, String)>, String> {
  let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
    .map_err(|e| format!("{dir}: {e}"))?
    .flatten()
    .filter_map(|f| Some((f.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(f.path()).ok()?)))
    .collect();
  out.sort();
  Ok(out)
}

fn normalize_css(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let bytes = text.as_bytes();
  let mut i = 0;
  while i < bytes.len() {
    if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
      i += 2;
      while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
        i += 1;
      }
      i = (i + 2).min(bytes.len());
    } else if bytes[i] == b'\\' {
      i += 1;
      if i >= bytes.len() {
        break;
      }
      if bytes[i].is_ascii_hexdigit() {
        let mut code = 0u32;
        let mut n = 0;
        while i < bytes.len() && n < 6 && bytes[i].is_ascii_hexdigit() {
          code = code * 16 + (bytes[i] as char).to_digit(16).unwrap();
          i += 1;
          n += 1;
        }
        if bytes.get(i) == Some(&b'\r') && bytes.get(i + 1) == Some(&b'\n') {
          i += 2;
        } else if bytes.get(i).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)) {
          i += 1;
        }
        if let Some(c) = char::from_u32(code).filter(|&c| c != '\0') {
          for lc in c.to_lowercase() {
            out.push(lc);
          }
        }
      } else if let Some(c) = text[i..].chars().next() {
        i += c.len_utf8();
        if !matches!(c, '\n' | '\r' | '\x0c') {
          for lc in c.to_lowercase() {
            out.push(lc);
          }
        }
      }
    } else {
      let c = text[i..].chars().next().unwrap();
      i += c.len_utf8();
      for lc in c.to_lowercase() {
        out.push(lc);
      }
    }
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  const OWN: [(&str, &str); 6] = [
    ("theme.json", r#"{"language":1}"#),
    ("schema.json", r#"{"title":"text","stock":["in","out"],"said":[{"id":"text","words":"text"}]}"#),
    ("home.view.html", "<main><h1 class=\"root\">{title}</h1><p if=\"stock == 'out'\">Sold out</p></main>"),
    ("home.view.md", "# {title}\n\n<group if=\"stock == 'out'\">Sold out.</group>"),
    ("home.css", ".root { color: var(--brand-leaf); }"),
    ("tokens.json", r##"{"brand-leaf":"#063"}"##),
  ];
  fn read(page: &str, more: &[(&str, &str)]) -> Result<Theme, String> {
    let kept = OWN.iter().filter(|(n, _)| more.iter().all(|m| m.0 != *n));
    let own = kept.chain(more).map(|(n, t)| (n.to_string(), t.to_string())).collect();
    Theme::read(&Offer::default(), own, page).map_err(|f| f[0].to_string())
  }
  fn refuses(more: (&str, &str), says: &str) {
    let e = read("home", &[more]).err().expect(says);
    assert!(e.contains(says), "{e}")
  }
  fn reader() -> Reader {
    Reader::new("en-AU", "UTC", None, surface_view::Moment(0))
  }

  #[test]
  fn a_theme_answers_in_both_forms() {
    let (t, d) = (read("home", &[]).unwrap(), json!({"title": "Tide mug", "stock": "out", "said": []}));
    assert!(t.holds(&d) && !t.holds(&json!({"title": "Tide mug"})));
    assert!(t.page(&d, &reader()).unwrap().contains(">Tide mug</h1><p>Sold out</p>"));
    assert_eq!(t.markdown(&d, &reader()).unwrap().unwrap().trim(), "# Tide mug\n\nSold out.");
  }
  #[test]
  fn a_page_of_a_theme_may_have_a_schema_of_its_own() {
    let more = [("card.schema.json", r#"{"name":"text"}"#), ("card.view.html", "<p>{name}</p>")];
    assert!(read("card", &more).is_ok(), "{:?}", read("card", &more).err());
    assert!(read("home", &more).is_ok());
    assert!(read("card", &more[1..]).err().unwrap().contains("name"));
  }
  #[test]
  fn a_theme_names_its_own_tokens_and_no_others() {
    assert!(read("home", &[]).is_ok(), "{:?}", read("home", &[]).err());
    for bad in
      [r#"{"leaf":"red"}"#, r#"{"brand-Leaf":"red"}"#, r#"{"brand-a:b":"red"}"#, r#"{"brand-leaf":"red;}"}"#, r#"{"brand-leaf":"url(x)"}"#]
    {
      assert!(read("home", &[("tokens.json", bad)]).is_err(), "{bad}")
    }
  }
  #[test]
  fn a_theme_cannot_do_what_only_code_may() {
    refuses(("x.ts", "alert(1)"), "cannot bring a script");
    for name in ["reset.css", "tokens.css", "base.css", "faces.css", "001:tokens.css"] {
      refuses((name, ":root { --x: red; }"), "layered");
    }
    for bad in [
      "@import url(https://evil.test/x.css);",
      "@IMPORT 'x.css';",
      "@\\69mport 'https://evil.test/x.css';",
      "@font-face { font-family: x; }",
      ".root { background: URL(https://evil.test/a.png); }",
      ".root { background: u\\72 l(https://evil.test/a.png); }",
      ".root { background: \\75\\72\\6c(https://evil.test/a.png); }",
      ".root { background: image-set('a.png' 1x); }",
      ".root { background: src('a.png'); }",
    ] {
      refuses(("home.css", bad), "external resources");
    }
    let huge = "a".repeat(MOST_BYTES + 1);
    refuses(("home.css", &huge), "size limit");
    refuses(("home.view.html", "<h1>{secret}</h1>"), "`secret` is not a field");
    refuses(("home.view.md", "# {title}"), "has a case for `stock` being `out`");
  }
  #[test]
  fn a_theme_cannot_hold_the_server() {
    let nested = "<main><group each=\"a in said\"><group each=\"b in said\"><i each=\"c in said\">{c.words}</i></group></group></main>";
    let t = read("home", &[("home.view.html", nested), ("home.css", ""), ("home.view.md", "# {title}")]).unwrap();
    let said: Vec<_> = (0..400).map(|i| json!({"id": i.to_string(), "words": "x"})).collect();
    let page = |n: usize| t.page(&json!({"title": "x", "stock": "in", "said": said[..n]}), &reader());
    assert!(page(3).is_ok() && page(400).is_err());
  }
  #[test]
  fn theme_tokens_land_in_the_brand_layer() {
    let base = Files::given([
      ("reset.css".into(), "* { margin: 0; }".into()),
      ("tokens.css".into(), ":root { --ink: #111; }".into()),
      ("base.css".into(), "body { color: var(--ink); }".into()),
    ]);
    let own: Vec<_> = OWN
      .iter()
      .filter(|(n, _)| *n != "tokens.json")
      .chain(&[("tokens.json", r##"{"ink":"#222","brand-leaf":"#063"}"##)])
      .map(|(n, t)| (n.to_string(), t.to_string()))
      .collect();
    let t = Theme::over(base, &Offer::default(), own, "home").unwrap();
    let brand_at = t.css.find("@layer brand{").expect("brand layer");
    let tokens_at = t.css.find("@layer tokens{").expect("tokens layer");
    let base_at = t.css.find("@layer base{").expect("base layer");
    let comp_at = t.css.find("@layer component{").expect("component layer");
    assert!(tokens_at < base_at && base_at < brand_at && brand_at < comp_at, "{}", t.css);
    let tokens_slice = &t.css[tokens_at..base_at];
    let brand_slice = &t.css[brand_at..comp_at];
    assert!(!tokens_slice.contains("--brand-leaf") && !tokens_slice.contains("#222"), "{tokens_slice}");
    assert!(brand_slice.contains("--brand-leaf:#063") && brand_slice.contains("--ink:#222"), "{brand_slice}");
  }
  #[test]
  fn a_theme_bundles_multiple_pages_into_one_stylesheet() {
    let base = Files::given([
      ("reset.css".into(), "* { margin: 0; }".into()),
      ("tokens.css".into(), ":root { --ink: #111; }".into()),
      ("base.css".into(), "body { color: var(--ink); }".into()),
    ]);
    let more = [
      ("card.schema.json", r#"{"name":"text"}"#),
      ("card.view.html", "<section class=\"box flex\">{name}</section>"),
      ("card.css", ".box { color: var(--brand-leaf); }"),
    ];
    let own: Vec<_> = OWN.iter().chain(&more).map(|(n, t)| (n.to_string(), t.to_string())).collect();
    let pages = ThemePages::over(base, &Offer::default(), own, &["home", "card"]).unwrap();
    let css = pages.css();
    assert!(!pages.id().is_empty());
    assert!(css.contains(".home_root") && css.contains(".card_box") && css.contains(".flex"), "{css}");
    for layer in ["@layer reset{", "@layer tokens{", "@layer base{", "@layer brand{"] {
      assert_eq!(css.matches(layer).count(), 1, "{layer} in {css}");
    }
    let home = pages.get("home").unwrap();
    let card = pages.get("card").unwrap();
    assert!(pages.get("missing").is_none());
    assert!(home.page(&json!({"title": "Tide", "stock": "in", "said": []}), &reader()).unwrap().contains(">Tide</h1>"));
    assert!(card.page(&json!({"name": "Mug"}), &reader()).unwrap().contains(">Mug</section>"));
  }
  #[test]
  fn markup_only_theme_validates_and_renders_without_bundling_css() {
    let own: Vec<_> = OWN.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect();
    let full = Theme::over(Files::default(), &Offer::default(), own.clone(), "home").unwrap();
    let fast = Theme::markup(Files::default(), &Offer::default(), own, "home").unwrap();
    assert!(!full.css.is_empty() && fast.css.is_empty());
    let data = json!({"title": "Tide mug", "stock": "out", "said": []});
    assert_eq!(full.page(&data, &reader()).unwrap(), fast.page(&data, &reader()).unwrap());
    let bad: Vec<_> = OWN
      .iter()
      .filter(|(n, _)| *n != "home.css")
      .chain(&[("home.css", ".root { color: var(--missing); }")])
      .map(|(n, t)| (n.to_string(), t.to_string()))
      .collect();
    assert!(Theme::markup(Files::default(), &Offer::default(), bad, "home").is_err());
  }
}
