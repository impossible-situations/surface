use std::{collections::BTreeSet, fs, path::Path};

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn part_names(text: &str) -> Vec<String> {
    let mut found = vec![];
    let mut rest = text;
    while let Some((_, after)) = rest.split_once("<part name=\"") {
        if let Some((name, tail)) = after.split_once('"') {
            if name.starts_with(|c: char| c.is_ascii_uppercase()) {
                found.push(name.to_string());
            }
            rest = tail;
        } else {
            break;
        }
    }
    found
}

#[test]
fn the_framework_names_no_app_and_no_part_of_the_kit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let mut kit_files = vec![];
    walk(&root.join("crates/surface-kit"), &mut kit_files);
    let mut parts = BTreeSet::new();
    for file in kit_files {
        if file.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".view.html")) {
            parts.extend(part_names(&fs::read_to_string(&file).unwrap()));
        }
    }
    assert!(!parts.is_empty());

    let quoted: Vec<String> = parts.iter().map(|p| format!("\"{p}\"")).collect();
    let mut hits = vec![];
    for (crate_name, folder) in [("surface", "src"), ("surface", "runtime"), ("surface-view", "src")] {
        let mut files = vec![];
        walk(&root.join("crates").join(crate_name).join(folder), &mut files);
        for file in files {
            if !matches!(file.extension().and_then(|e| e.to_str()), Some("rs" | "ts" | "json")) {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap_or(&text);
            for bad in ["surface-kit", "surface_kit", "blocks/", "examples/"] {
                if code.contains(bad) {
                    hits.push(format!("{}: {bad}", file.display()));
                }
            }
            for q in &quoted {
                if code.contains(q.as_str()) {
                    hits.push(format!("{}: {q}", file.display()));
                }
            }
        }
    }
    assert!(hits.is_empty(), "framework references kit/example: {hits:?}");
}
