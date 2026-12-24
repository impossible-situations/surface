use crate::Config;
use std::path::{Path, PathBuf};

#[cfg(feature = "tools")]
pub(crate) const FRAMEWORK: &str = env!("CARGO_MANIFEST_DIR");

#[derive(Clone, Copy, Debug)]
pub struct Library {
    pub name: &'static str,
    pub at: &'static str,
}

pub(crate) fn borrowed(path: &Path) -> Option<(&str, &str)> {
    let named = path.to_str()?.strip_prefix('@')?;
    Some(named.split_once('/').unwrap_or((named, "")))
}

#[derive(Clone, Debug)]
pub struct Places {
    pub source: PathBuf,
    pub build: PathBuf,
    pub store: PathBuf,
    pub libraries: Vec<Library>,
}
impl Places {
    pub fn new(home: &str) -> Places {
        let at = |n: &str, d: &str| PathBuf::from(std::env::var(n).unwrap_or(d.into()));
        let own = |d: &str| PathBuf::from(home).join(d).display().to_string();
        Places {
            source: at("SURFACE_SOURCE", home),
            build: at("SURFACE_BUILD", &own("build")),
            store: at("SURFACE_STORE", &own("build/store")),
            libraries: vec![],
        }
    }
    pub fn with(mut self, l: Vec<Library>) -> Places {
        self.libraries = l;
        self
    }
    pub fn at(&self, path: &Path) -> PathBuf {
        borrowed(path)
            .and_then(|(n, rest)| self.libraries.iter().find(|l| l.name == n).map(|l| Path::new(l.at).join(rest)))
            .unwrap_or_else(|| self.source.join(path))
    }
    pub fn config(&self) -> Result<Config, String> {
        let at = self.source.join("surface.json");
        let text = std::fs::read_to_string(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        let c: Config = serde_json::from_str(&text).map_err(|e| format!("{}:{}:{} config {e}", at.display(), e.line(), e.column()))?;
        for (n, _) in c.sources.iter().chain(&c.themes).chain(&c.kit).chain(&c.behaviours).filter_map(|s| borrowed(s)) {
            if !self.libraries.iter().any(|l| l.name == n) {
                return Err(format!("{}: config there is no library called `{n}`. Give it to the app with `.library(…)`", at.display()));
            }
        }
        Ok(c)
    }
}
