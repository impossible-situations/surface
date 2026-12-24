use crate::{
    Config, Places,
    check::{self, list},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use surface_view::{FACES, Files, LAYERED, html::Node, plan::Set};

fn tags(nodes: &[Node], out: &mut BTreeSet<String>, icons: &mut BTreeSet<String>) {
    for n in nodes {
        if let Node::El(e) = n {
            out.insert(e.tag.clone());
            if e.tag == "Icon"
                && let Some(i) = e.text("name").filter(|i| !i.contains('{'))
            {
                icons.insert(i.into());
            }
            tags(&e.kids, out, icons)
        }
    }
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
                .find(|s| !kit.contains(&p.at(s)) && !s.starts_with("@") && !s.to_string_lossy().starts_with('@'))
                .ok_or("surface.json has no source of your own to copy into")?,
        )
        .join("ui");
    let from = Files::load(&kit).map_err(|f| list(&f))?;
    let have = check::files(c, p).map_err(|f| list(&f))?;
    let set = Set::read(&from, &check::modules(c)).map_err(|f| list(&from.locate(f)))?;
    let folder = |stem: &str| from.0.get(&format!("{stem}.view.html")).and_then(|f| f.path.parent()).map(Path::to_path_buf);
    if names.is_empty() {
        return Err("name a component, as in `cargo run -- add dialog`".into());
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
        let into = to.join(at.file_name().unwrap());
        if into.exists() {
            if names.contains(&stem) {
                return Err(format!("{} is already yours", into.display()));
            }
            continue;
        }
        copied.push((at.clone(), into));
        let mut used = BTreeSet::new();
        for d in set.defs.values().filter(|d| d.stem == stem) {
            tags(&d.kids, &mut used, &mut icons)
        }
        for d in set.defs.values().filter(|d| used.contains(&d.name) && d.stem != stem && !have.0.contains_key(&d.file)) {
            next.push(d.stem.clone())
        }
    }
    let io = |e: std::io::Error| e.to_string();
    let copy =
        |f: &Path, to: &Path| std::fs::create_dir_all(to).and_then(|_| std::fs::copy(f, to.join(f.file_name().unwrap()))).map_err(io);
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
            if let Some(f) = from.0.get(n) {
                std::fs::create_dir_all(&theme).and_then(|_| std::fs::write(theme.join(n), &f.bytes)).map_err(io)?;
                said += &format!("{}\n", theme.join(n).display())
            }
        }
        for (n, f) in from.0.iter().filter(|(n, _)| from.text(FACES).contains(&format!("/assets/{n}")) || n.ends_with(".txt")) {
            copy(&f.path, &theme)?;
            said += &format!("{}\n", theme.join(n).display())
        }
    } else {
        let mine: String = have.layers("tokens.css").iter().map(|n| have.text(n)).chain([css.clone()]).collect::<Vec<_>>().join("\n");
        let (mine, theirs) = (declared(&mine), from.layers("tokens.css").iter().map(|n| from.text(n)).collect::<String>());
        let lack: Vec<String> = wanted(&css)
            .into_iter()
            .filter(|w| !mine.iter().any(|m| m.0 == *w))
            .map(|w| format!("  {w}: {};\n", declared(&theirs).iter().find(|d| d.0 == w).map_or("…", |d| d.1)))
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
