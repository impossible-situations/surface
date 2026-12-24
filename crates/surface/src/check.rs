use crate::{Config, Fields, Page, Places};
use std::collections::{BTreeMap, BTreeSet};
use surface_view::{
    Fault, Files, Pos,
    plan::{self, Plan, Set},
};

pub struct Checked {
    pub plans: Vec<Plan>,
    pub texts: Vec<Plan>,
    pub letters: BTreeMap<String, String>,
    pub css: String,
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
    c.modules.always.iter().chain(&c.modules.wanted).cloned().collect()
}

pub fn check(c: &Config, p: &Places, pages: &[Page]) -> Result<Checked, Vec<Fault>> {
    these(c, files(c, p)?, pages)
}
/// The same app with only the symbols its views use in each sprite.
pub fn lean(c: &Config, pages: &[Page], mut b: Checked) -> Result<Checked, Vec<Fault>> {
    let mut used: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (file, name) in b.plans.iter().chain(&b.texts).flat_map(|p| &p.symbols) {
        used.entry(file.clone()).or_default().insert(name.clone());
    }
    for (n, names) in &used {
        let f = b.files.0.get_mut(n).expect("a plan names files that were read");
        f.bytes = surface_view::trimmed(&String::from_utf8_lossy(&f.bytes), names).into_bytes()
    }
    let sends: Vec<_> = b.plans.into_iter().map(|p| p.sends).collect();
    let mut b = these(c, b.files, pages)?;
    for (p, s) in b.plans.iter_mut().zip(sends) {
        p.sends = s
    }
    Ok(b)
}
/// The stylesheet as it would be without what only one view needs, by that view.
pub fn without_each(b: &Checked) -> BTreeMap<String, String> {
    let set = Set::read(&b.files, &[]).expect("these files were read before");
    let all = |skip: usize| {
        let rest = || b.plans.iter().enumerate().filter(move |(i, _)| *i != skip).map(|x| x.1);
        set.css.bundle(&rest().flat_map(|p| p.comps.clone()).collect(), &rest().flat_map(|p| p.utils.clone()).collect(), &set.assets)
    };
    b.plans.iter().enumerate().map(|(i, p)| (p.name.clone(), all(i))).collect()
}
pub fn whole(c: &Config, p: &Places, pages: &[Page], forms: Option<fn() -> Result<Fields, Vec<Fault>>>) -> Result<Checked, Vec<Fault>> {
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
    match views(c, &files, pages) {
        Ok((plans, texts, letters, css, notes, assets)) => {
            let notes = files.locate(notes);
            Ok(Checked {
                plans,
                texts,
                letters,
                css,
                notes,
                assets,
                files,
                types: pages.iter().map(|p| (p.name.to_string(), p.mark())).collect(),
            })
        }
        Err(f) => Err(files.locate(f)),
    }
}

type Views = (Vec<Plan>, Vec<Plan>, BTreeMap<String, String>, String, Vec<Fault>, BTreeMap<String, String>);
fn views(c: &Config, files: &Files, pages: &[Page]) -> Result<Views, Vec<Fault>> {
    let set = Set::read(files, &modules(c))?;
    let (mut plans, mut texts, mut letters, mut bad) = (vec![], vec![], BTreeMap::new(), vec![]);
    for page in pages {
        match set.plan(page.name, &page.ty) {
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
                plans.push(p)
            }
            Err(f) => bad.extend(f),
        }
        if set.has_text(page.name) {
            match set.text(page.name, &page.ty) {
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
    Ok((plans, texts, letters, css, notes, set.assets.clone()))
}

/// The styles a message carries with it. A mail program runs no script and fetches nothing the message leans on.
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
    set.css
        .letter(&p.comps.iter().cloned().collect(), &p.utils.iter().cloned().collect())
        .map_err(|e| refuse(e, "a letter's styles use the app's tokens and plain values"))
}

/// Puts the names an app gave in place of the ones its views take from data.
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
            s.fields.remove(ANY);
            s.fields.extend(names.iter().map(|n| (n.clone(), false)))
        }
    }
    if bad.is_empty() { Ok(()) } else { Err(bad) }
}
/// Forms with a field the app has not named, which a release cannot compare with the next.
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
const ANY: &str = "*";

pub fn list(f: &[Fault]) -> String {
    f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n")
}
