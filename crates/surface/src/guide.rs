use std::{path::PathBuf, rc::Rc};
use surface_view::{
    Fault, Files,
    parts::{Def, kebab},
    plan::Set,
};

#[derive(Clone, Default, Debug)]
pub struct Guide {
    pub name: String,
    pub stem: String,
    pub about: String,
    pub group: String,
    pub when: String,
    pub text: String,
    pub example: String,
    /// Its example is a whole page, such as a sidebar.
    pub fills: bool,
    pub parts: Vec<Part>,
    pub scripts: Vec<String>,
}
#[derive(Clone, Default, Debug)]
pub struct Part {
    pub name: String,
    pub about: String,
    pub required: bool,
    pub params: Vec<Param>,
}
#[derive(Clone, Default, Debug)]
pub struct Param {
    pub name: String,
    pub takes: String,
    pub unset: String,
}

const EXAMPLE: &str = ".example.html";

pub(crate) fn examples(files: &mut Files) {
    let found: Vec<_> = files.0.keys().filter_map(|n| n.strip_suffix(EXAMPLE).map(String::from)).collect();
    for stem in found {
        let f = files.0.remove(&format!("{stem}{EXAMPLE}")).expect("just found");
        files.0.insert(format!("{stem}-example.view.html"), f);
    }
}

pub fn read(dirs: &[PathBuf]) -> Result<Vec<Guide>, Vec<Fault>> {
    let files = Files::load(dirs)?;
    Ok(all(&files, &Set::read(&files, &[])?))
}

pub(crate) fn all(files: &Files, set: &Set) -> Vec<Guide> {
    let mut stems: Vec<&str> = set.defs.values().map(|d| d.stem.as_str()).collect();
    stems.sort();
    stems.dedup();
    stems.into_iter().map(|s| one(files, set, s)).collect()
}

fn one(files: &Files, set: &Set, stem: &str) -> Guide {
    let mut defs: Vec<&Rc<Def>> = set.defs.values().filter(|d| d.stem == stem).collect();
    defs.sort_by_key(|d| (d.pos.line, d.pos.col));
    let first = defs[0];
    let written = files.text(&format!("{stem}.guide.md"));
    let (head, text) = written.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n")).unwrap_or(("", &written));
    let said =
        |key: &str| head.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':')).map_or(String::new(), |v| v.trim().to_string());
    let folder = files.0.get(&first.file).and_then(|f| f.path.parent());
    Guide {
        name: first.name.clone(),
        stem: stem.into(),
        about: first.about.clone(),
        group: said("group"),
        when: said("when"),
        text: text.trim().into(),
        fills: said("fills") == "page",
        example: files.text(&format!("{stem}{EXAMPLE}")).trim_end().into(),
        parts: defs.iter().map(|d| part(d)).collect(),
        scripts: files
            .0
            .iter()
            .filter(|(n, f)| f.path.parent() == folder && n.ends_with(".ts") && files.text(n).contains("island(\""))
            .map(|(n, _)| n.trim_end_matches(".ts").to_string())
            .collect(),
    }
}

fn part(d: &Def) -> Part {
    let unset = |p: &surface_view::parts::Param| match p.default.as_deref() {
        _ if p.auto => "made for you".into(),
        None => "required".into(),
        Some("") => String::new(),
        Some(s) => s.into(),
    };
    Part {
        name: d.name.clone(),
        about: d.about.clone(),
        required: d.required,
        params: d.params.iter().map(|p| Param { name: p.name.clone(), takes: p.takes.name(), unset: unset(p) }).collect(),
    }
}

impl Guide {
    /// Whether this is the one that someone names, as `Dialog`, `dialog` or `Dialog.Title`.
    pub fn is(&self, name: &str) -> bool {
        self.stem == kebab(name.split('.').next().unwrap_or(name)) || self.parts.iter().any(|p| p.name == name)
    }
    pub fn markdown(&self) -> String {
        let mut o = format!("# {}\n", self.name);
        let mut say = |s: String| {
            if !s.trim().is_empty() {
                o += &format!("\n{}\n", s.trim_end())
            }
        };
        say(if self.when.is_empty() { sentence(&self.about) } else { format!("Use it for {}.", self.when.trim_end_matches('.')) });
        say(self.text.clone());
        if !self.example.is_empty() {
            say(format!("## Example\n\n```html\n{}\n```", self.example))
        }
        say("## Takes".into());
        for p in &self.parts {
            let about = if p.about.is_empty() { String::new() } else { format!(" {}", sentence(&p.about)) };
            let params: String = p
                .params
                .iter()
                .map(|x| {
                    let unset = match x.unset.as_str() {
                        "" => String::new(),
                        "required" | "made for you" => format!(", {}", x.unset),
                        s => format!(", `{s}` unless set"),
                    };
                    format!("\n- `{}`: {}{unset}", x.name, x.takes)
                })
                .collect();
            say(format!("`<{}>`{}{about}\n{params}", p.name, if p.required { ", required." } else { "" }))
        }
        if !self.scripts.is_empty() {
            say(format!("Its script is `{}`, which loads when someone first uses it.", self.scripts.join("`, `")))
        }
        o
    }
}

pub fn sentence(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => format!("{}{}.", f.to_uppercase(), c.as_str().trim_end_matches('.')),
        None => String::new(),
    }
}
