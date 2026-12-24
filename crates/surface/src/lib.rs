#![deny(unreachable_pub)]

#[cfg(feature = "tools")]
pub mod add;
#[cfg(feature = "tools")]
mod build;
pub mod changes;
#[cfg(feature = "tools")]
pub mod check;
mod cli;
#[cfg(feature = "tools")]
mod dev;
mod draw;
pub mod feed;
#[cfg(feature = "tools")]
pub mod guide;
mod held;
pub mod http;
mod kept;
mod letter;
mod live;
mod pages;
pub mod reads;
pub mod release;
mod remembers;
#[cfg(feature = "tools")]
#[doc(hidden)]
pub mod scripts;
mod serve;
mod shelf;
mod show;
mod sites;
pub mod store;
mod stream;
#[cfg(feature = "tools")]
pub mod theme;
pub mod upload;

pub use changes::Changes;
pub use cli::{listen, run, start};
pub use feed::Feed;
pub use http::{Ask, At, Patch, Surface, later, take};
pub use letter::Letter;
pub use pages::{Drawn, Page, page};
pub use serve::serve;
pub use show::{Pieces, Show};
pub use sites::{Frame, Sites};
pub use upload::Upload;
pub use {surface_derive::Model, surface_view as view};

use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use store::Store;
use surface_view::Fault;

pub type Fields = BTreeMap<&'static str, Vec<String>>;
pub type ReadForms = fn() -> Result<Fields, Vec<Fault>>;

#[derive(Clone)]
pub struct Settings {
    pub(crate) home: &'static str,
    pub(crate) hosts: Vec<String>,
    pub(crate) store: Option<Arc<dyn Store>>,
    pub(crate) forms: Option<ReadForms>,
    pub(crate) changes: Option<Changes>,
    pub(crate) shelf: usize,
    pub(crate) key: Option<Vec<u8>>,
    pub(crate) at: String,
    pub(crate) among: bool,
    pub(crate) frame: Option<Framing>,
    pub(crate) leads: Vec<String>,
    pub(crate) libraries: Vec<Library>,
}
impl Settings {
    pub fn new(home: &'static str) -> Settings {
        Settings {
            home,
            hosts: vec![],
            store: None,
            forms: None,
            changes: None,
            shelf: 64 << 20,
            key: None,
            at: String::new(),
            among: false,
            frame: None,
            leads: vec![],
            libraries: vec![],
        }
    }
    pub fn hosts(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Settings {
        self.hosts = names.into_iter().map(Into::into).filter(|n| !n.is_empty()).collect();
        self
    }
    pub fn store(mut self, s: impl Store + 'static) -> Settings {
        self.store = Some(Arc::new(s));
        self
    }
    pub fn changes(mut self, c: Changes) -> Settings {
        self.changes = Some(c);
        self
    }
    pub fn shelf(mut self, bytes: usize) -> Settings {
        self.shelf = bytes;
        self
    }
    pub fn key(mut self, k: impl Into<Vec<u8>>) -> Settings {
        self.key = Some(k.into());
        self
    }
    #[cfg(feature = "tools")]
    pub(crate) fn named(&self) -> String {
        self.at.strip_prefix('/').map_or(String::new(), |n| format!("{n:<12}"))
    }
    pub fn at(mut self, at: impl Into<String>) -> Settings {
        self.at = at.into();
        self
    }
    pub fn leads_to(mut self, sites: impl IntoIterator<Item = impl Into<String>>) -> Settings {
        self.leads.extend(sites.into_iter().map(Into::into));
        self
    }
    pub fn library(mut self, l: Library) -> Settings {
        self.libraries.push(l);
        self
    }
    pub fn forms(mut self, read: ReadForms) -> Settings {
        self.forms = Some(read);
        self
    }
}

#[derive(Clone, Copy)]
pub struct Library {
    pub name: &'static str,
    pub at: &'static str,
}

type Routes = Box<dyn FnOnce(Surface) -> axum::Router + Send>;
pub(crate) type Framing = Arc<dyn Fn(&Ask) -> Frame + Send + Sync>;
pub struct App {
    pub(crate) settings: Settings,
    port: u16,
    pub(crate) pages: Vec<Page>,
    pub(crate) routes: Routes,
    alone: Option<axum::Router>,
    pub(crate) outside: Option<axum::Router>,
}
impl App {
    pub fn new(home: &'static str, port: u16, pages: Vec<Page>, routes: impl FnOnce(Surface) -> axum::Router + Send + 'static) -> App {
        App {
            settings: Settings::new(home).hosts(std::env::var("PUBLIC_HOST").unwrap_or_default().split(',').map(str::trim)),
            port,
            pages,
            routes: Box::new(routes),
            alone: None,
            outside: None,
        }
    }
    pub fn alone(mut self, routes: axum::Router) -> App {
        self.alone = Some(routes);
        self
    }
    pub fn outside(mut self, routes: axum::Router) -> App {
        self.outside = Some(routes);
        self
    }
    pub fn with(mut self, change: impl FnOnce(Settings) -> Settings) -> App {
        self.settings = change(self.settings);
        self
    }
    pub fn forms(mut self, read: ReadForms) -> App {
        self.settings = self.settings.forms(read);
        self
    }
    pub fn changes(mut self, c: Changes) -> App {
        self.settings = self.settings.changes(c);
        self
    }
    pub fn library(mut self, l: Library) -> App {
        self.settings = self.settings.library(l);
        self
    }
    pub fn key(mut self, k: impl Into<Vec<u8>>) -> App {
        self.settings = self.settings.key(k);
        self
    }
}

#[derive(Deserialize, serde::Serialize, Clone)]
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
    pub reader: ReaderConfig,
    #[serde(default)]
    pub budgets: BTreeMap<String, usize>,
    #[serde(default)]
    pub accepts: Vec<String>,
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default)]
    pub remembers: remembers::Remembers,
    #[serde(default)]
    pub examples: bool,
}
#[derive(Deserialize, serde::Serialize, Clone, Default)]
pub struct Layout {
    pub pages: Vec<String>,
    pub widths: Vec<u32>,
}
#[derive(Deserialize, serde::Serialize, Clone)]
#[serde(default)]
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
const ALWAYS: [&str; 6] = ["links", "forms", "shortcuts", "commands", "zone", "ahead"];
const WANTED: [&str; 14] =
    ["patch", "keep", "live", "unsaved", "filter", "refresh", "overlay", "later", "draft", "guess", "stream", "fill", "follow", "upload"];
#[derive(Deserialize, serde::Serialize, Clone)]
pub struct ReaderConfig {
    pub language: String,
    pub zone: String,
    pub follow: bool,
}

#[cfg(feature = "tools")]
pub(crate) const FRAMEWORK: &str = env!("CARGO_MANIFEST_DIR");

#[derive(Clone)]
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
        let held = path
            .to_str()
            .and_then(|p| p.strip_prefix('@'))
            .map(|p| p.split_once('/').unwrap_or((p, "")))
            .and_then(|(n, rest)| self.libraries.iter().find(|l| l.name == n).map(|l| Path::new(l.at).join(rest)));
        held.unwrap_or_else(|| self.source.join(path))
    }
    pub fn config(&self) -> Result<Config, String> {
        let at = self.source.join("surface.json");
        let text = std::fs::read_to_string(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        let c: Config = serde_json::from_str(&text).map_err(|e| format!("{}:{}:{} config {e}", at.display(), e.line(), e.column()))?;
        for named in c.sources.iter().chain(&c.themes).chain(&c.kit).filter_map(|s| s.to_str()?.strip_prefix('@')) {
            let n = named.split('/').next().unwrap();
            if !self.libraries.iter().any(|l| l.name == n) {
                return Err(format!("{}: config there is no library called `{n}`. Give it to the app with `.library(…)`", at.display()));
            }
        }
        Ok(c)
    }
}
