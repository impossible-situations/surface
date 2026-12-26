use std::{collections::BTreeMap, path::PathBuf};
use surface_view::{
  FACES, Fault, Files, LAYERED, Pos, Ty, View, digest,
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

const WORK: u64 = 100_000;
const MOST_BYTES: usize = 256 * 1024;

impl Theme {
  pub fn read(offer: &Offer, own: Vec<(String, String)>, page: &str) -> Result<Theme, Vec<Fault>> {
    Theme::over(Files::load(&offer.parts)?, offer, own, page)
  }
  pub fn over(mut files: Files, offer: &Offer, own: Vec<(String, String)>, page: &str) -> Result<Theme, Vec<Fault>> {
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
    let schema = own
      .iter()
      .find(|(n, _)| *n == format!("{page}.schema.json"))
      .or_else(|| own.iter().find(|(n, _)| n == "schema.json"))
      .ok_or_else(|| refuse("schema.json", "there is no schema.json".into(), "it says what the page is given"))?;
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
    let ty = serde_json::from_str(&schema.1)
      .map_err(|e| e.to_string())
      .and_then(|v| Ty::read("page", &v))
      .map_err(|e| refuse("schema.json", e, "a type is text, number, bool, moment, money, a list of choices, [{…}] or {…}"))?;
    let id = digest(own.iter().map(|(n, t)| format!("{n}\n{t}\n")).collect::<String>().as_bytes());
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
    let set_here: String = tokens.iter().map(|(n, v)| format!("  --{n}: {v};\n")).collect();
    files.put(Files::given([("tokens.css".to_string(), format!(":root {{\n{set_here}}}\n"))]));
    let mut set = Set::read(&files, modules)?;
    for (name, real) in &mut set.assets {
      if let Some(served) = assets.get(name).filter(|_| !brought.contains(name)) {
        real.clone_from(served)
      }
    }
    let html = set.plan(page, &ty)?;
    let text = if set.has_text(page) { Some(set.text(page, &ty)?) } else { None };
    let bad: Vec<Fault> = text.iter().flat_map(|t| plan::agree(&html, t)).collect();
    if !bad.is_empty() {
      return Err(bad);
    }
    let css = set.css.bundle(&html.comps.iter().cloned().collect(), &html.utils.iter().cloned().collect(), &set.assets);
    let html = html.placed(&|n| assets.get(&format!("{n}.js")).map(|f| format!("/assets/{f}")));
    Ok(Theme { html, text, css, id, ty })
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
}
