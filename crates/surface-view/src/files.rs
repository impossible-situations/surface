use crate::{Fault, Pos};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub const FACES: &str = "faces.css";
pub const LAYERED: [&str; 3] = ["reset.css", "tokens.css", "base.css"];

#[derive(Clone)]
pub struct File {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub over: Option<PathBuf>,
}

#[derive(Clone, Default)]
pub struct Files(pub BTreeMap<String, File>);

impl Files {
    pub fn load(dirs: &[PathBuf]) -> Result<Files, Vec<Fault>> {
        fn walk(dir: &Path, out: &mut Files, bad: &mut Vec<Fault>) {
            let mut found: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
            found.sort();
            for p in found {
                if p.is_dir() {
                    walk(&p, out, bad);
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                if let Some(was) = out.0.get(&name) {
                    bad.push(Fault::new(
                        &name,
                        Pos::START,
                        "name",
                        format!("the name is already taken by {}", was.path.display()),
                        Some("rename one of them".into()),
                    ));
                    continue;
                }
                let bytes = std::fs::read(&p).unwrap_or_default();
                out.0.insert(name, File { path: p, bytes, over: None });
            }
        }
        let (mut out, mut bad) = (Files::default(), vec![]);
        for d in dirs {
            let mut next = Files::default();
            walk(d, &mut next, &mut bad);
            out.put(next);
        }
        if bad.is_empty() { Ok(out) } else { Err(bad) }
    }
    pub fn given(all: impl IntoIterator<Item = (String, String)>) -> Files {
        Files(all.into_iter().map(|(n, t)| (n.clone(), File { path: n.into(), bytes: t.into_bytes(), over: None })).collect())
    }
    pub fn put(&mut self, next: Files) {
        let mut layer = self.0.keys().filter_map(|n| n.split_once(':')?.0.parse::<usize>().ok()).max().map_or(0, |m| m + 1);
        for (n, mut f) in next.0 {
            if LAYERED.contains(&n.as_str()) && self.0.contains_key(&n) {
                self.0.insert(format!("{layer:03}:{n}"), f);
                layer += 1;
                continue;
            }
            if n == "icons.svg"
                && let Some(was) = self.0.get(&n)
            {
                f.bytes = merged(&String::from_utf8_lossy(&was.bytes), &String::from_utf8_lossy(&f.bytes)).into_bytes()
            }
            if let Some(stem) = n.strip_suffix(".view.html")
                && let Some(at) = self.0.get(&n).and_then(|was| was.path.parent()).map(Path::to_path_buf)
            {
                let shared_dir = self.0.iter().any(|(k, file)| k != &n && k.ends_with(".view.html") && file.path.parent() == Some(&at));
                if shared_dir {
                    self.0.retain(|k, file| {
                        file.path.parent() != Some(&at)
                            || file.over.is_some()
                            || (k != &n && !k.strip_prefix(stem).is_some_and(|r| r.starts_with('.')))
                    });
                } else {
                    self.0.retain(|_, file| file.path.parent() != Some(&at) || file.over.is_some());
                }
                f.over = Some(at);
            }
            self.0.insert(n, f);
        }
    }
    pub fn layers(&self, n: &str) -> Vec<&String> {
        let mut all: Vec<_> = self.0.keys().filter(|k| k.rsplit(':').next() == Some(n)).collect();
        all.sort_by_key(|k| k.contains(':'));
        all
    }
    pub fn text(&self, n: &str) -> String {
        self.0.get(n).map(|f| String::from_utf8_lossy(&f.bytes).into_owned()).unwrap_or_default()
    }
    pub fn island(&self, n: &str) -> bool {
        n.ends_with(".ts") && self.text(n).contains("island(\"")
    }
    pub fn locate(&self, faults: Vec<Fault>) -> Vec<Fault> {
        faults.into_iter().map(|f| Fault { file: self.0.get(&f.file).map_or(f.file.clone(), |p| near_here(&p.path)), ..f }).collect()
    }
}
fn near_here(p: &Path) -> String {
    let whole = p.canonicalize().unwrap_or_else(|_| p.into());
    std::env::current_dir()
        .ok()
        .and_then(|d| Some(whole.strip_prefix(d.canonicalize().ok()?).ok()?.display().to_string()))
        .unwrap_or_else(|| p.display().to_string())
}

const SYMBOL: &str = "<symbol id=\"";
pub(crate) fn symbols(sheet: &str) -> impl Iterator<Item = (&str, &str)> {
    sheet.match_indices(SYMBOL).filter_map(|(at, _)| {
        let id = sheet[at + SYMBOL.len()..].split('"').next()?;
        let end = sheet[at..].find("</symbol>").map_or(sheet.len(), |n| at + n + "</symbol>".len());
        Some((id, &sheet[at..end]))
    })
}
pub fn trimmed(sheet: &str, used: &BTreeSet<String>) -> String {
    let Some(start) = sheet.find("<symbol") else { return sheet.into() };
    let kept: String = symbols(sheet).filter(|s| used.contains(s.0)).map(|s| s.1).collect();
    format!("{}{kept}</svg>", sheet[..start].trim_end())
}
fn merged(under: &str, over: &str) -> String {
    let taken: BTreeSet<&str> = symbols(over).map(|s| s.0).collect();
    let kept: String = symbols(under).filter(|s| !taken.contains(s.0)).map(|s| format!("{}\n", s.1)).collect();
    match over.rfind("</svg>") {
        Some(end) => format!("{}{kept}{}", &over[..end], &over[end..]),
        None => over.into(),
    }
}

pub fn digest(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().take(6).map(|x| format!("{x:02x}")).collect()
}
pub fn hashed(name: &str, b: &[u8]) -> String {
    match name.rsplit_once('.') {
        Some((stem, end)) => format!("{stem}.{}.{end}", digest(b)),
        None => format!("{name}.{}", digest(b)),
    }
}
