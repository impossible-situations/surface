use crate::remembers::Remembers;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub sources: Vec<PathBuf>,
    #[serde(default)]
    pub kit: Option<PathBuf>,
    #[serde(default)]
    pub behaviours: Option<PathBuf>,
    #[serde(default)]
    pub themes: Vec<PathBuf>,
    #[serde(default)]
    pub modules: Modules,
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub reader: ReaderConfig,
    #[serde(default)]
    pub budgets: Budgets,
    #[serde(default)]
    pub accepts: Vec<String>,
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default)]
    pub remembers: Remembers,
    #[serde(default)]
    pub examples: bool,
}
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Budgets {
    pub view_css: Option<usize>,
    #[serde(flatten)]
    pub files: BTreeMap<String, usize>,
}
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub pages: Vec<String>,
    pub widths: Vec<u32>,
}
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Modules {
    pub always: Vec<String>,
    pub wanted: Vec<String>,
    pub kinds: BTreeMap<String, Vec<String>>,
}
impl Default for Modules {
    fn default() -> Modules {
        let all = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
        Modules { always: all(&ALWAYS), wanted: all(&WANTED), kinds: BTreeMap::new() }
    }
}
pub(crate) const ALWAYS: [&str; 6] = ["links", "forms", "shortcuts", "commands", "zone", "ahead"];
pub(crate) const WANTED: [&str; 14] =
    ["patch", "keep", "live", "unsaved", "filter", "refresh", "overlay", "later", "draft", "guess", "stream", "fill", "follow", "upload"];
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct ReaderConfig {
    pub language: String,
    pub zone: String,
    pub follow: bool,
}
impl Default for ReaderConfig {
    fn default() -> ReaderConfig {
        ReaderConfig { language: "en".into(), zone: "UTC".into(), follow: false }
    }
}
