use std::{collections::BTreeMap, path::PathBuf};
use surface_view::{
    Fault, Files, Pos, Ty, View, digest,
    kept::{self, Kept},
    plan::{self, Plan, Set},
    reader::Reader,
    render::{self, Stopped},
};

/// What an app gives a theme to use: its components, the files it serves and the browser modules it has.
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

/// More than any real page needs, and little enough to answer in a few milliseconds.
const WORK: u64 = 100_000;

impl Theme {
    pub fn read(offer: &Offer, own: Vec<(String, String)>, page: &str) -> Result<Theme, Vec<Fault>> {
        let Offer { parts, assets, modules } = offer;
        let refuse = |file: &str, text: String, help: &str| vec![Fault::new(file, Pos::START, "theme", text, Some(help.into()))];
        if let Some((n, _)) = own.iter().find(|(n, _)| n.ends_with(".ts") || n.ends_with(".js")) {
            return Err(refuse(n, "a theme cannot bring a script".into(), "use the parts it is given for behaviour"));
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
                format!(
                    "this theme is written in version {written} of the view language, and this program reads up to {}",
                    surface_view::LANGUAGE
                ),
                "update the program before the theme",
            ));
        }
        let ty = serde_json::from_str(&schema.1)
            .map_err(|e| e.to_string())
            .and_then(|v| Ty::read("page", &v))
            .map_err(|e| refuse("schema.json", e, "a type is text, number, bool, moment, money, a list of choices, [{…}] or {…}"))?;
        let id = digest(own.iter().map(|(n, t)| format!("{n}\n{t}\n")).collect::<String>().as_bytes());
        let mut files = Files::load(parts)?;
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
            if v.contains([';', '{', '}', '\\', '<']) || v.contains("url(") || v.contains("/*") {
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
        let css = set.css.bundle(&html.comps.iter().cloned().collect(), &html.utils.iter().cloned().collect(), assets);
        let html = html.placed(&|n| assets.get(&format!("{n}.js")).map(|f| format!("/assets/{f}")));
        Ok(Theme { html, text, css, id, ty })
    }
    /// Reads every theme in a folder again, as before a release that changes the parts they are given.
    pub fn all(offer: &Offer, dir: &str, page: &str) -> Result<(usize, Vec<Vec<Fault>>), String> {
        let mut dirs: Vec<PathBuf> =
            std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?.flatten().map(|f| f.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        let bad: Vec<_> = dirs
            .iter()
            .filter_map(|d| {
                let at = d.display().to_string();
                Theme::read(offer, folder(&at).ok()?, page)
                    .err()
                    .map(|f| f.into_iter().map(|f| Fault { file: format!("{at}/{}", f.file), ..f }).collect())
            })
            .collect();
        Ok((dirs.len() - bad.len(), bad))
    }
    /// The page drawn as far as it can be without the values its data only names, to be kept for everyone.
    pub fn keep(&self, data: &serde_json::Value, reader: &Reader) -> Result<Kept, Stopped> {
        kept::keep(&self.html, data, reader, WORK)
    }
    pub fn holds(&self, data: &serde_json::Value) -> bool {
        self.ty.holds(data)
    }
    pub fn page(&self, data: &serde_json::Value, reader: &Reader) -> Result<String, Stopped> {
        render::within(&self.html, data, reader, WORK)
    }
    /// The same, to put inside another view.
    pub fn view(&self, data: &serde_json::Value, reader: &Reader) -> Result<View, Stopped> {
        self.page(data, reader).map(|html| View::kept(&html))
    }
    pub fn markdown(&self, data: &serde_json::Value, reader: &Reader) -> Option<Result<String, Stopped>> {
        self.text.as_ref().map(|t| render::within(t, data, reader, WORK))
    }
}

/// Stands in for wherever themes are kept.
pub fn folder(dir: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .map_err(|e| format!("{dir}: {e}"))?
        .flatten()
        .filter(|f| f.file_name() != "data.json")
        .filter_map(|f| Some((f.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(f.path()).ok()?)))
        .collect();
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(page: &str, more: &[(&str, &str)]) -> Result<Theme, String> {
        let mut own = vec![
            ("theme.json", r#"{"language":1}"#),
            ("schema.json", r#"{"title":"text"}"#),
            ("home.view.html", "<h1 class=\"root\">{title}</h1>"),
            ("home.css", ".root { color: var(--brand-leaf); }"),
            ("tokens.json", r##"{"brand-leaf":"#063"}"##),
        ];
        for (n, t) in more {
            own.retain(|(o, _)| o != n);
            own.push((n, t))
        }
        Theme::read(&Offer::default(), own.into_iter().map(|(n, t)| (n.into(), t.into())).collect(), page).map_err(|f| f[0].to_string())
    }
    #[test]
    fn a_page_of_a_theme_may_have_a_schema_of_its_own() {
        let more = [
            ("card.schema.json", r#"{"name":"text"}"#),
            ("card.view.html", "<p>{name}</p>"),
            ("home.view.html", "<h1 class=\"root\">{title}</h1>"),
        ];
        assert!(read("card", &more).is_ok(), "{:?}", read("card", &more).err());
        assert!(read("home", &more).is_ok());
        assert!(read("card", &[("card.view.html", "<p>{name}</p>")]).err().unwrap().contains("name"));
    }
    #[test]
    fn a_theme_names_its_own_tokens_and_no_others() {
        assert!(read("home", &[]).is_ok(), "{:?}", read("home", &[]).err());
        for bad in [
            r#"{"leaf":"red"}"#,
            r#"{"brand-Leaf":"red"}"#,
            r#"{"brand-a:b":"red"}"#,
            r#"{"brand-leaf":"red;}"}"#,
            r#"{"brand-leaf":"url(x)"}"#,
        ] {
            assert!(read("home", &[("tokens.json", bad)]).is_err(), "{bad}")
        }
    }
}
