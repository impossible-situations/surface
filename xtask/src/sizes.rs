use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use surface::{
    Modules, scripts,
    view::{Fault, Files, plan::Set},
};
use surface_kit::{BLOCKS, KIT};

const LIMITS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/surface-kit/sizes.json");
const RUNTIME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/surface/runtime");

type Weights = BTreeMap<String, usize>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    scripts: BTreeMap<usize, Vec<String>>,
    styles: BTreeMap<usize, Vec<String>>,
    runtime: BTreeMap<usize, Vec<String>>,
}

fn scripts(roots: &[&str]) -> Weights {
    roots.iter().flat_map(|r| scripts::ready(Path::new(r))).map(|(n, code)| (n, scripts::weight(&code))).collect()
}

fn styles() -> Result<Weights, String> {
    let said = |f: Vec<Fault>| surface::check::list(&f);
    let files = Files::load(&[KIT.at.into(), BLOCKS.at.into()]).map_err(said)?;
    let set = Set::read(&files, &Modules::default().wanted).map_err(said)?;
    let sheet = |of: BTreeSet<String>| scripts::weight(&set.css.bundle(&of, &BTreeSet::new(), &BTreeMap::new()));
    let base = sheet(BTreeSet::new());
    let own = set.css.sheets.keys().map(|n| (n.clone(), sheet(BTreeSet::from([n.clone()])).saturating_sub(base)));
    Ok(own.chain([("theme".to_string(), base), ("everything".to_string(), sheet(set.css.sheets.keys().cloned().collect()))]).collect())
}

fn held(kind: &str, weights: &Weights, limits: &BTreeMap<usize, Vec<String>>, faults: &mut Vec<String>) {
    let mut most: BTreeMap<&str, usize> = BTreeMap::new();
    for (limit, names) in limits {
        for name in names {
            if most.insert(name, *limit).is_some() {
                faults.push(format!("sizes.json lists `{name}` twice under {kind}"))
            }
        }
    }
    println!("{kind}{:>w$}{:>8}", "bytes", "most", w = 34 - kind.len());
    for (name, bytes) in weights {
        match most.remove(name.as_str()) {
            Some(limit) => {
                println!("  {name:<24}{bytes:>8}{limit:>8}");
                if *bytes > limit {
                    faults.push(format!("{name} is {bytes} bytes of {kind}, over its limit of {limit}"))
                }
            }
            None => faults.push(format!("{name} is {bytes} bytes of {kind}, and sizes.json gives it no limit")),
        }
    }
    faults.extend(most.keys().map(|name| format!("sizes.json limits `{name}` under {kind}, and there is none")));
}

pub fn check() -> Result<(), String> {
    let limits: Limits = serde_json::from_str(&std::fs::read_to_string(LIMITS).map_err(|e| format!("{LIMITS}: {e}"))?)
        .map_err(|e| format!("sizes.json: {e}"))?;
    let mut faults = vec![];
    held("scripts", &scripts(&[KIT.at, BLOCKS.at]), &limits.scripts, &mut faults);
    held("styles", &styles()?, &limits.styles, &mut faults);
    held("runtime", &scripts(&[RUNTIME]), &limits.runtime, &mut faults);
    if faults.is_empty() { Ok(()) } else { Err(faults.join("\n")) }
}
