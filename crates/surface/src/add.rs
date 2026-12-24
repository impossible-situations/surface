use crate::{
    Config, Places,
    check::{self, list},
    places::borrowed,
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use surface_view::{
    FACES, Files, LAYERED,
    html::{El, Node},
    plan::Set,
};

const ICON: &str = "/assets/icons.svg#";

fn elements<'n>(nodes: &'n [Node], see: &mut dyn FnMut(&'n El)) {
    for n in nodes {
        if let Node::El(e) = n {
            see(e);
            elements(&e.kids, see)
        }
    }
}
fn icon(e: &El, set: &Set) -> Option<String> {
    let written = |e: &El, name: &str| e.text(name).filter(|v| !v.contains('{')).map(String::from);
    if let Some(i) = written(e, "href").and_then(|h| h.strip_prefix(ICON).map(String::from)) {
        return Some(i);
    }
    let mut param = None;
    elements(&set.defs.get(&e.tag)?.kids, &mut |e| {
        param = param.or(e.text("href").and_then(|h| h.strip_prefix(ICON)?.strip_prefix('{')?.strip_suffix('}')))
    });
    written(e, param?)
}
fn declared(css: &str) -> Vec<(&str, &str)> {
    css.split([';', '{', '}'])
        .filter_map(|d| d.trim().split_once(':'))
        .filter(|d| d.0.starts_with("--"))
        .map(|(n, v)| (n.trim(), v.trim()))
        .collect()
}
fn wanted(css: &str) -> BTreeSet<&str> {
    css.split("var(").skip(1).map(|v| v.split([')', ',']).next().unwrap().trim()).collect()
}

pub fn add(c: &Config, p: &Places, names: &[String]) -> Result<String, String> {
    let kit: Vec<PathBuf> = match &c.kit {
        Some(k) => vec![p.at(k)],
        None => p.libraries.iter().map(|l| l.at.into()).collect(),
    };
    if kit.is_empty() {
        return Err("there is no kit to copy from. Give the app one with `.library(…)`, or name its folder as `kit` in surface.json".into());
    }
    let to = p
        .source
        .join(
            c.sources
                .iter()
                .rev()
                .find(|s| !kit.contains(&p.at(s)) && borrowed(s).is_none())
                .ok_or("surface.json has no source of your own to copy into")?,
        )
        .join("ui");
    let from = Files::load(&kit).map_err(|f| list(&f))?;
    let have = check::files(c, p).map_err(|f| list(&f))?;
    let set = Set::read(&from, &check::modules(c)).map_err(|f| list(&from.locate(f)))?;
    let folder = |stem: &str| from.0.get(&format!("{stem}.view.html")).and_then(|f| f.path.parent()).map(Path::to_path_buf);
    if names.is_empty() {
        return Err("name a component, as in `cargo surface add dialog`".into());
    }

    let (mut next, mut took, mut icons, mut copied, mut said) = (names.to_vec(), BTreeSet::new(), BTreeSet::new(), vec![], String::new());
    while let Some(stem) = next.pop() {
        if !took.insert(stem.clone()) {
            continue;
        }
        let at = folder(&stem).ok_or_else(|| {
            let all: BTreeSet<&str> = set.defs.values().map(|d| d.stem.as_str()).collect();
            format!("the kit has no `{stem}`. It has {}", all.into_iter().collect::<Vec<_>>().join(", "))
        })?;
        let dir_name = at.file_name().map(std::ffi::OsStr::to_os_string).unwrap_or_else(|| stem.clone().into());
        let into = to.join(&dir_name);
        if into.exists() {
            if names.contains(&stem) {
                return Err(format!("{} is already yours", into.display()));
            }
            continue;
        }
        if !copied.iter().any(|(a, _)| a == &at) {
            copied.push((at.clone(), into));
        }
        let mut used = BTreeSet::new();
        for d in set.defs.values().filter(|d| d.stem == stem) {
            elements(&d.kids, &mut |e| {
                used.insert(e.tag.clone());
                icons.extend(icon(e, &set))
            })
        }
        for d in set.defs.values().filter(|d| used.contains(&d.name) && d.stem != stem && !have.0.contains_key(&d.file)) {
            next.push(d.stem.clone())
        }
    }
    let io = |e: std::io::Error| e.to_string();
    let copy = |f: &Path, to: &Path| -> Result<(), String> {
        let name = f.file_name().ok_or_else(|| format!("{} has no file name", f.display()))?;
        std::fs::create_dir_all(to).and_then(|_| std::fs::copy(f, to.join(name))).map(|_| ()).map_err(io)
    };
    let mut css = String::new();
    for (at, into) in &copied {
        for (n, f) in from.0.iter().filter(|(_, f)| f.path.parent() == Some(at)) {
            copy(&f.path, into)?;
            if n.ends_with(".css") {
                css += &from.text(n)
            }
        }
        said += &format!("{}\n", into.display());
    }

    let theme: PathBuf = to.join("theme");
    if have.layers("tokens.css").is_empty() {
        for n in LAYERED.into_iter().chain([FACES]) {
            let layers = from.layers(n);
            if !layers.is_empty() {
                let combined: String = layers.iter().map(|k| from.text(k)).collect::<Vec<_>>().join("\n");
                std::fs::create_dir_all(&theme).and_then(|_| std::fs::write(theme.join(n), combined)).map_err(io)?;
                said += &format!("{}\n", theme.join(n).display())
            }
        }
        let faces = from.text(FACES);
        for (n, f) in from.0.iter().filter(|(n, _)| faces.contains(&format!("/assets/{n}")) || n.ends_with(".txt")) {
            copy(&f.path, &theme)?;
            said += &format!("{}\n", theme.join(n).display())
        }
    } else {
        let mine: String = have.layers("tokens.css").iter().map(|n| have.text(n)).chain([css.clone()]).collect::<Vec<_>>().join("\n");
        let mine = declared(&mine);
        let theirs_src: String = from.layers("tokens.css").iter().map(|n| from.text(n)).collect();
        let theirs = declared(&theirs_src);
        let lack: Vec<String> = wanted(&css)
            .into_iter()
            .filter(|w| !mine.iter().any(|m| m.0 == *w))
            .map(|w| format!("  {w}: {};\n", theirs.iter().find(|d| d.0 == w).map_or("…", |d| d.1)))
            .collect();
        if !lack.is_empty() {
            said += &format!("add these to your tokens.css\n{}", lack.concat())
        }
    }
    if !icons.is_empty() {
        if have.0.contains_key("icons.svg") {
            let mine = have.text("icons.svg");
            let lack: Vec<String> = icons.iter().filter(|i| !mine.contains(&format!("id=\"{i}\""))).cloned().collect();
            if !lack.is_empty() {
                said += &format!("add these to your icons.svg: {}\n", lack.join(", "))
            }
        } else if let Some(f) = from.0.get("icons.svg") {
            std::fs::create_dir_all(&theme).and_then(|_| std::fs::write(theme.join("icons.svg"), &f.bytes)).map_err(io)?;
            said += &format!("{}\n", theme.join("icons.svg").display())
        }
    }
    Ok(said)
}
