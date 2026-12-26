mod letter;

use crate::{Fault, Files, Pos, hint};
use lightningcss::{
  css_modules::{Config, Pattern},
  properties::custom::Variable,
  properties::{Property, PropertyId},
  stylesheet::{MinifyOptions, ParserOptions, PrinterOptions, StyleSheet},
  targets::{Browsers, Targets},
  values::{color::CssColor, length::LengthValue, time::Time},
  visit_types,
  visitor::{Visit, VisitTypes, Visitor},
};
use std::{
  cell::Cell,
  collections::{BTreeMap, BTreeSet, HashMap},
  sync::OnceLock,
};

fn targets() -> Targets {
  let v = |major: u32, minor: u32| Some(major << 16 | minor << 8);
  Targets::from(Browsers {
    chrome: v(123, 0),
    edge: v(123, 0),
    firefox: v(128, 0),
    safari: v(17, 5),
    ios_saf: v(17, 5),
    ..Browsers::default()
  })
}

pub struct Decl {
  pub name: String,
  pub css: String,
  pub sets: Vec<String>,
}
type Set = (Vec<String>, String);
type Resolved = (String, Vec<String>, Vec<String>);
pub struct Class {
  pub pos: Pos,
  pub base: Vec<Decl>,
}
pub struct Sheet {
  pub file: String,
  pub src: String,
  pub classes: BTreeMap<String, Class>,
  pub states: Vec<(String, String, Pos)>,
}
pub struct Styles {
  pub sheets: BTreeMap<String, Sheet>,
  pub tokens: BTreeSet<String>,
  reset: String,
  token_src: String,
  base_src: String,
  brand_src: String,
  scoped: BTreeMap<String, OnceLock<String>>,
}

const FIXED: &[(&str, &str, &str)] = &[
  ("flex", "display", "flex"),
  ("grid", "display", "grid"),
  ("flex-wrap", "flex-wrap", "wrap"),
  ("flex-col", "flex-direction", "column"),
  ("grow", "flex-grow", "1"),
  ("items-center", "align-items", "center"),
  ("items-end", "align-items", "flex-end"),
  ("justify-between", "justify-content", "space-between"),
];
const SCALED: &[(&str, &str)] = &[("gap", "gap"), ("p", "padding"), ("mt", "margin-block-start"), ("mb", "margin-block-end")];

fn word(s: &str) -> &str {
  &s[..s.find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')).unwrap_or(s.len())]
}

enum Bit<'a> {
  Open(usize, &'a str),
  Decl(usize, &'a str),
  Close,
}

fn scan<'a>(src: &'a str, f: &mut dyn FnMut(Bit<'a>)) {
  let b = src.as_bytes();
  let (mut a, mut i, mut round) = (0, 0, 0usize);
  let trim = |a: usize, i: usize| {
    let t = &src[a..i];
    (a + t.len() - t.trim_start().len(), t.trim())
  };
  while i < b.len() {
    if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
      i += src[i + 2..].find("*/").map_or(b.len() - i, |n| n + 4);
      if src[a..i].trim_start().starts_with("/*") {
        a = i
      }
      continue;
    }
    match b[i] {
      q @ (b'"' | b'\'') => {
        i += 1;
        while i < b.len() && b[i] != q {
          i += 1 + (b[i] == b'\\') as usize
        }
      }
      b'(' => round += 1,
      b')' => round = round.saturating_sub(1),
      b'{' => {
        let (p, t) = trim(a, i);
        f(Bit::Open(p, t));
        a = i + 1
      }
      c @ (b';' | b'}') if round == 0 => {
        let (p, t) = trim(a, i);
        if !t.is_empty() {
          f(Bit::Decl(p, t))
        }
        if c == b'}' {
          f(Bit::Close)
        }
        a = i + 1
      }
      _ => {}
    }
    i += 1;
  }
}

fn unmasked(s: &str, brackets: bool, mut f: impl FnMut(usize)) {
  let b = s.as_bytes();
  let (mut i, mut depth) = (0, 0usize);
  while i < b.len() {
    if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
      i += s[i + 2..].find("*/").map_or(b.len() - i, |n| n + 4);
      continue;
    }
    if matches!(b[i], b'"' | b'\'') {
      let q = b[i];
      i += 1;
      while i < b.len() && b[i] != q {
        i += 1 + (b[i] == b'\\') as usize
      }
      i += (i < b.len()) as usize;
      continue;
    }
    if brackets {
      match b[i] {
        b'[' => {
          if depth == 0 {
            f(i)
          }
          depth += 1;
          i += 1;
          continue;
        }
        b']' => {
          depth = depth.saturating_sub(1);
          i += 1;
          continue;
        }
        b'(' if depth > 0 || s[..i].rsplit("::").next().is_some_and(|n| n.starts_with("view-transition") && word(n) == n) => {
          depth += 1;
          i += 1;
          continue;
        }
        b')' if depth > 0 => {
          depth -= 1;
          i += 1;
          continue;
        }
        _ => {}
      }
    }
    if depth == 0 && s.is_char_boundary(i) {
      f(i)
    }
    i += 1;
  }
}

#[derive(Default)]
struct Look {
  vars: Vec<String>,
  colour: bool,
  long: Option<String>,
  time: bool,
}
impl<'i> Visitor<'i> for Look {
  type Error = std::convert::Infallible;
  fn visit_types(&self) -> VisitTypes {
    visit_types!(COLORS | LENGTHS | TIMES | VARIABLES)
  }
  fn visit_color(&mut self, c: &mut CssColor) -> Result<(), Self::Error> {
    let clear = matches!(c, CssColor::RGBA(c) if c.alpha == 0);
    self.colour |= !clear && !matches!(c, CssColor::CurrentColor | CssColor::System(_));
    Ok(())
  }
  fn visit_length(&mut self, l: &mut LengthValue) -> Result<(), Self::Error> {
    match l {
      LengthValue::Px(n) if n.abs() > 2.0 => self.long = Some(format!("{n}px")),
      LengthValue::Rem(n) if *n != 0.0 => self.long = Some(format!("{n}rem")),
      _ => {}
    }
    Ok(())
  }
  fn visit_time(&mut self, t: &mut Time) -> Result<(), Self::Error> {
    self.time |= t.to_ms() != 0.0;
    Ok(())
  }
  fn visit_variable(&mut self, v: &mut Variable<'i>) -> Result<(), Self::Error> {
    self.vars.push(v.name.ident.0.to_string());
    v.visit_children(self)
  }
}

fn sets(id: &PropertyId<'_>) -> Vec<String> {
  match id.longhands() {
    Some(l) => l.iter().flat_map(sets).collect(),
    None => {
      let mut n = id.name().to_string();
      for (l, p) in [("block-start", "top"), ("block-end", "bottom"), ("inline-start", "left"), ("inline-end", "right")] {
        n = n.replace(l, p)
      }
      vec![match n.strip_prefix("inset-") {
        Some(s) => s.into(),
        None => match n.as_str() {
          "inline-size" => "width".into(),
          "block-size" => "height".into(),
          _ => n,
        },
      }]
    }
  }
}

struct Locator<'a> {
  src: &'a str,
  last: Cell<(usize, Pos)>,
}
impl<'a> Locator<'a> {
  fn new(src: &'a str) -> Self {
    Self { src, last: Cell::new((0, Pos::START)) }
  }
  fn at(&self, i: usize) -> Pos {
    let (from, before) = match self.last.get() {
      (n, p) if n <= i => (n, p),
      _ => (0, Pos::START),
    };
    let step = Pos::at(&self.src[from..], i - from);
    let col = if step.line == 1 { before.col + step.col - 1 } else { step.col };
    let pos = Pos { line: before.line + step.line - 1, col };
    self.last.set((i, pos));
    pos
  }
}

fn reaches(src: &str, tags: &[&str]) -> Vec<(String, Pos)> {
  let mut out = vec![];
  let loc = Locator::new(src);
  scan(src, &mut |b| {
    if let Bit::Open(a, t) = b
      && !t.starts_with('@')
    {
      unmasked(t, true, |i| {
        if t.as_bytes()[i].is_ascii_lowercase() && !t[..i].ends_with(|p: char| p.is_alphanumeric() || "-_.:#[\"=".contains(p)) {
          let w = word(&t[i..]);
          if tags.contains(&w) {
            out.push((w.into(), loc.at(a + i)))
          }
        }
      })
    }
  });
  out
}

fn declared(src: &str) -> BTreeSet<String> {
  let mut out = BTreeSet::new();
  scan(src, &mut |b| {
    if let Bit::Decl(_, t) = b
      && let Some((n, _)) = t.split_once(':')
      && n.starts_with("--")
    {
      out.insert(n.trim().to_string());
    }
  });
  out
}

pub const BRAND: &str = "brand:tokens.css";

impl Styles {
  pub fn read(files: &Files, tags: &[(&str, &str)]) -> Result<Styles, Vec<Fault>> {
    let read = |n: &str| files.text(n);
    let all = |n: &str| files.layers(n).iter().map(|n| read(n)).collect::<Vec<_>>().join("\n");
    let token_src = all(crate::FACES)
      + &files.layers("tokens.css").into_iter().filter(|n| n.as_str() != BRAND).map(|n| read(n)).collect::<Vec<_>>().join("\n");
    let (reset, base_src) = (all("reset.css"), all("base.css"));
    let brand_src = if files.0.contains_key(BRAND) { read(BRAND) } else { String::new() };
    let mut tokens = declared(&token_src);
    if !brand_src.is_empty() {
      tokens.extend(declared(&brand_src));
    }
    let mut bad = vec![];
    for n in ["reset.css", crate::FACES, "tokens.css"].iter().flat_map(|n| files.layers(n)) {
      Self::parses(n, &read(n), &mut bad)
    }
    for n in files.layers("base.css") {
      for (c, x) in &Self::sheet(n, &read(n), &tokens, &mut bad).classes {
        let text = format!("`.{c}` is a class, and base.css styles bare elements");
        bad.push(Fault::new(n, x.pos, "style", text, Some("move it to a component's stylesheet".into())))
      }
    }
    let mut sheets = BTreeMap::new();
    for file in files.0.keys() {
      let Some(n) =
        file.strip_suffix(".css").filter(|_| file != crate::FACES && !crate::LAYERED.iter().any(|l| file.rsplit(':').next() == Some(l)))
      else {
        continue;
      };
      let src = read(file);
      let others: Vec<&str> = tags.iter().filter(|t| t.1 != n).map(|t| t.0).collect();
      for (tag, pos) in reaches(&src, &others) {
        let text = format!("this reaches into <{tag}>, which has its own stylesheet");
        bad.push(Fault::new(file, pos, "style", text, Some("pass it a parameter, or arrange it with a utility class".into())))
      }
      sheets.insert(n.to_string(), Self::sheet(file, &src, &tokens, &mut bad));
    }
    if bad.is_empty() {
      let scoped = sheets.keys().map(|k| (k.clone(), OnceLock::new())).collect();
      Ok(Styles { sheets, tokens, reset, token_src, base_src, brand_src, scoped })
    } else {
      Err(bad)
    }
  }

  fn parses(file: &str, src: &str, bad: &mut Vec<Fault>) {
    if let Err(e) = StyleSheet::parse(src, ParserOptions::default()) {
      let pos = e.loc.as_ref().map_or(Pos::START, |l| Pos { line: l.line as usize + 1, col: l.column as usize });
      return bad.push(Fault::new(file, pos, "style", e.kind.to_string(), None));
    }
    let mut open = vec![];
    scan(src, &mut |bit| match bit {
      Bit::Open(a, _) => open.push(a),
      Bit::Close => drop(open.pop()),
      Bit::Decl(..) => {}
    });
    if let Some(a) = open.pop() {
      bad.push(Fault::new(file, Pos::at(src, a), "style", "this rule is never closed".into(), Some("add its `}`".into())))
    }
  }

  fn sheet(file: &str, src: &str, tokens: &BTreeSet<String>, bad: &mut Vec<Fault>) -> Sheet {
    Self::parses(file, src, bad);
    let own = declared(src);
    let loc = Locator::new(src);
    let mut classes: BTreeMap<String, Class> = BTreeMap::new();
    let mut states = vec![];
    let mut open: Vec<(Option<String>, Vec<Set>)> = vec![];
    scan(src, &mut |bit| {
      let mut fault = |i: usize, text: String, help: Option<String>| bad.push(Fault::new(file, loc.at(i), "style", text, help));
      match bit {
        Bit::Close => {
          open.pop();
        }
        Bit::Open(a, t) => {
          let mut bare = None;
          if !t.starts_with('@') {
            let bytes = t.as_bytes();
            let mut other = false;
            unmasked(t, true, |i| match bytes[i] {
              b'.' => {
                let w = word(&t[i + 1..]);
                if !w.is_empty() && !w.as_bytes()[0].is_ascii_digit() {
                  classes.entry(w.into()).or_insert_with(|| Class { pos: loc.at(a + i), base: vec![] });
                  if i == 0 { bare = Some(w) } else { other = true }
                } else {
                  other = true
                }
              }
              b'#' => {
                other = true;
                fault(a + i, "an id selector outranks every class".into(), Some("give the element a class".into()))
              }
              b'[' => {
                other = true;
                if t[i..].starts_with("[data-") {
                  let n = word(&t[i + 1..]);
                  if let Some(v) = t[i + 1 + n.len()..].strip_prefix('=') {
                    let said = match v.chars().next() {
                      Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or_default(),
                      _ => word(v),
                    };
                    states.push((n.into(), said.into(), loc.at(a + i)))
                  }
                }
              }
              b => {
                if bare.is_none_or(|w| i > w.len() && !b.is_ascii_whitespace()) {
                  other = true
                }
              }
            });
            if other {
              bare = None
            }
            if open.is_empty()
              && let Some(c) = bare
              && classes.get(c).is_some_and(|k| !k.base.is_empty())
            {
              fault(a, format!("`.{c}` is written twice"), Some("put both rules in one".into()))
            }
          }
          open.push((bare.map(String::from), vec![]));
        }
        Bit::Decl(a, t) => {
          let Some((prop, v)) = t.split_once(':') else { return };
          let (prop, start) = (prop.trim(), a + prop.len() + 1 + v.len() - v.trim_start().len());
          let v = v.trim();
          if prop == "composes" {
            return fault(a, "`composes` is refused".into(), Some("give the element both classes".into()));
          }
          let find = |s: &str| start + v.find(s).unwrap_or(0);
          let mut important = None;
          unmasked(v, false, |i| {
            if important.is_none() && v.as_bytes()[i] == b'!' && word(v[i + 1..].trim_start()).eq_ignore_ascii_case("important") {
              important = Some(start + i)
            }
          });
          if let Some(at) = important {
            fault(
              at,
              "`!important` is refused".into(),
              Some("layers already put a component above the base and a utility above a component".into()),
            )
          }
          let id = PropertyId::from(prop);
          let Ok(mut p) = Property::parse_string(id.clone(), v, ParserOptions::default()) else { return };
          let mut look = Look::default();
          let _ = p.visit(&mut look);
          for n in look.vars.iter().filter(|n| !tokens.contains(*n) && !own.contains(*n)) {
            fault(find(n), format!("there is no token `{n}`"), hint(n, tokens.iter().chain(&own)))
          }
          if look.colour {
            fault(start, "a colour is written here".into(), Some("name a token from tokens.css".into()))
          }
          if let Some(l) = look.long {
            fault(start, format!("the length `{l}` is off the scale"), Some("name a space, size or radius token".into()))
          }
          if look.time {
            fault(
              start,
              "a duration is written here".into(),
              Some("name a motion token, which is zero for people who ask for less motion".into()),
            )
          }
          let sets = sets(&id);
          if let Some((_, before)) = open.last_mut() {
            if let Some((_, was)) = before.iter().find(|(s, _)| s.iter().all(|x| sets.contains(x))) {
              fault(a, format!("`{prop}` undoes the `{was}` above it"), Some(format!("delete `{was}`, or write it after `{prop}`")))
            }
            before.push((sets.clone(), prop.into()));
          }
          if let [(Some(c), _)] = open.as_slice()
            && let Some(c) = classes.get_mut(c)
          {
            c.base.push(Decl {
              name: prop.into(),
              css: p.to_css_string(false, PrinterOptions::default()).unwrap_or_else(|_| t.into()),
              sets,
            });
          }
        }
      }
    });
    Sheet { file: file.into(), src: src.into(), classes, states }
  }

  pub fn utility(&self, n: &str) -> Option<(&'static str, String)> {
    if let Some(f) = FIXED.iter().find(|f| f.0 == n) {
      return Some((f.1, f.2.into()));
    }
    let (p, s) = n.split_once('-')?;
    let (_, prop) = SCALED.iter().find(|x| x.0 == p)?;
    self.tokens.contains(&format!("--space-{s}")).then(|| (*prop, format!("var(--space-{s})")))
  }
  fn steps(&self) -> Vec<&str> {
    self.tokens.iter().filter_map(|t| t.strip_prefix("--space-")).collect()
  }
  fn names(&self) -> Vec<String> {
    FIXED
      .iter()
      .map(|f| f.0.to_string())
      .chain(SCALED.iter().flat_map(|p| self.steps().into_iter().map(move |s| format!("{}-{s}", p.0))))
      .collect()
  }

  pub fn resolve(&self, comp: &str, list: &str, own: bool) -> Result<Resolved, (String, Option<String>)> {
    let sheet = self.sheets.get(comp).filter(|_| own);
    let (mut out, mut used, mut utils) = (vec![], vec![], vec![]);
    let mut held: HashMap<String, &str> = HashMap::new();
    for c in list.split_whitespace() {
      let sets: Vec<String> = if let Some(k) = sheet.and_then(|s| s.classes.get(c)) {
        out.push(format!("{comp}_{c}"));
        used.push(c.to_string());
        k.base.iter().flat_map(|d| d.sets.clone()).collect()
      } else if let Some((p, _)) = self.utility(c) {
        out.push(c.into());
        utils.push(c.to_string());
        sets(&PropertyId::from(p))
      } else {
        let have: Vec<String> = sheet.iter().flat_map(|s| s.classes.keys().cloned()).chain(self.names()).collect();
        let h = hint(c, &have).or(Some(if own {
          format!("add it to {comp}.css, or use a layout utility")
        } else {
          "a component takes layout utilities only; change its look in its own stylesheet".into()
        }));
        return Err((format!("`{c}` is not a class of {comp} or a layout utility"), h));
      };
      for s in sets {
        if let Some(o) = held.insert(s.clone(), c).filter(|o| *o != c) {
          return Err((
            format!("`{o}` and `{c}` both set {s}"),
            Some("the order of names here decides nothing, so set it in one of them".into()),
          ));
        }
      }
    }
    Ok((out.join(" "), used, utils))
  }

  pub fn notes(&self) -> Vec<Fault> {
    let all: Vec<_> = self
      .sheets
      .values()
      .flat_map(|s| s.classes.iter().filter(|(n, k)| *n != "root" && !k.base.is_empty()).map(move |(n, k)| (s, n, k)))
      .collect();
    let mut out = vec![];
    for (i, (s, n, k)) in all.iter().enumerate() {
      for (s2, n2, k2) in &all[i + 1..] {
        if s.file == s2.file {
          continue;
        }
        let both: Vec<_> = k.base.iter().filter(|d| k2.base.iter().any(|e| e.css == d.css)).map(|d| d.name.as_str()).collect();
        if both.iter().all(|p| {
          ["display", "gap", "padding", "margin", "align", "justify", "grid", "flex", "inline-size", "font-size"]
            .iter()
            .any(|l| p.starts_with(l))
        }) {
          continue;
        }
        let most = k.base.len().max(k2.base.len());
        if (n == n2 && both.len() == most) || (both.len() >= 3 && both.len() * 3 >= most * 2) {
          let (l, whole) = (&s2.classes[*n2].pos.line, both.len() == most);
          let how = if whole { "is the same as" } else { "nearly matches" };
          let text = format!("`.{n}` {how} `.{n2}` at {}:{l} ({})", s2.file, both.join(", "));
          out.push(Fault::new(&s.file, k.pos, "note", text, Some("one shared component would hold it once".into())));
        }
      }
    }
    out
  }

  pub fn list(&self) -> String {
    let mut o = String::from("tokens\n");
    let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for t in &self.tokens {
      let t = &t[2..];
      groups.entry(t.split_once('-').map_or("other", |x| x.0)).or_default().push(t);
    }
    for v in groups.values() {
      o += &format!("  {}\n", v.iter().map(|t| format!("--{t}")).collect::<Vec<_>>().join("  "))
    }
    o += "utilities\n";
    for f in FIXED {
      o += &format!("  {:<16} {}: {}\n", f.0, f.1, f.2)
    }
    for s in SCALED {
      o += &format!("  {:<16} {}: var(--space-…)\n", format!("{}-{{{}}}", s.0, self.steps().join(",")), s.1)
    }
    o += "stylesheets\n";
    for s in self.sheets.values() {
      o += &format!(
        "  {:<16} {}\n",
        s.file,
        s.classes
          .iter()
          .map(|(n, k)| format!(
            ".{n}{}",
            if k.base.is_empty() {
              String::new()
            } else {
              format!(" ({})", k.base.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", "))
            }
          ))
          .collect::<Vec<_>>()
          .join("  ")
      )
    }
    o
  }

  fn scope(s: &Sheet) -> String {
    let names = Config { pattern: Pattern::parse("[name]_[local]").unwrap(), custom_idents: false, grid: false, ..Config::default() };
    let options = ParserOptions { filename: s.file.clone(), css_modules: Some(names), ..ParserOptions::default() };
    StyleSheet::parse(&s.src, options).unwrap().to_css(PrinterOptions::default()).unwrap().code
  }
  fn push_components(&self, comps: &BTreeSet<String>, o: &mut String) {
    for c in comps {
      let Some(s) = self.sheets.get(c) else { continue };
      if let Some(slot) = self.scoped.get(c) {
        o.push_str(slot.get_or_init(|| Self::scope(s)));
      } else {
        o.push_str(&Self::scope(s));
      }
    }
  }
  fn components(&self, comps: &BTreeSet<String>) -> String {
    let mut o = String::new();
    self.push_components(comps, &mut o);
    o
  }
  fn push_utilities(&self, utils: &BTreeSet<String>, o: &mut String) {
    for u in utils {
      let (p, v) = self.utility(u).unwrap();
      o.push('.');
      o.push_str(u);
      o.push('{');
      o.push_str(p);
      o.push(':');
      o.push_str(&v);
      o.push('}');
    }
  }
  fn utilities(&self, utils: &BTreeSet<String>) -> String {
    let mut o = String::new();
    self.push_utilities(utils, &mut o);
    o
  }
  pub fn bundle(&self, comps: &BTreeSet<String>, utils: &BTreeSet<String>, assets: &BTreeMap<String, String>) -> String {
    let mut o = String::with_capacity(self.reset.len() + self.token_src.len() + self.base_src.len() + self.brand_src.len() + 256);
    o.push_str("@layer reset,tokens,base,brand,component,utility;\n@layer reset{");
    o.push_str(&self.reset);
    o.push_str("[hidden]:not([hidden=until-found]){display:none!important}}\n@layer tokens{");
    o.push_str(&self.token_src);
    o.push_str("}\n@layer base{");
    o.push_str(&self.base_src);
    o.push_str("}\n");
    if !self.brand_src.is_empty() {
      o.push_str("@layer brand{");
      o.push_str(&self.brand_src);
      o.push_str("}\n");
    }
    o.push_str("@layer component{\n");
    self.push_components(comps, &mut o);
    o.push_str("}\n@layer utility{");
    self.push_utilities(utils, &mut o);
    o.push_str("}\n");
    if o.contains("/assets/") {
      for (n, real) in assets {
        if o.contains(n.as_str()) {
          o = o.replace(&format!("/assets/{n}"), &format!("/assets/{real}"));
        }
      }
    }
    let mut all = StyleSheet::parse(&o, ParserOptions::default()).unwrap();
    all.minify(MinifyOptions { targets: targets(), ..MinifyOptions::default() }).unwrap();
    all.to_css(PrinterOptions { minify: true, targets: targets(), ..PrinterOptions::default() }).unwrap().code
  }
}
