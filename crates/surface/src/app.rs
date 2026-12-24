use crate::{Changes, Library, Page, Surface, sites::Framing, store::Store};
use axum::Router;
use std::{collections::BTreeMap, sync::Arc};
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
    pub fn cache_bytes(mut self, bytes: usize) -> Settings {
        self.shelf = bytes;
        self
    }
    pub fn outline_key(mut self, k: impl Into<Vec<u8>>) -> Settings {
        self.key = Some(k.into());
        self
    }
    #[cfg(feature = "tools")]
    pub(crate) fn named(&self) -> String {
        self.at.strip_prefix('/').map_or(String::new(), |n| format!("{n:<12}"))
    }
    pub fn mount_path(mut self, at: impl Into<String>) -> Settings {
        self.at = at.into();
        self
    }
    pub fn form_action_origins(mut self, sites: impl IntoIterator<Item = impl Into<String>>) -> Settings {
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

type Routes = Box<dyn FnOnce(Surface) -> Router + Send>;
pub struct App {
    pub(crate) settings: Settings,
    pub(crate) port: u16,
    pub(crate) pages: Vec<Page>,
    pub(crate) routes: Routes,
    pub(crate) alone: Option<Router>,
    pub(crate) outside: Option<Router>,
}
impl App {
    pub fn new(home: &'static str, port: u16, pages: Vec<Page>, routes: impl FnOnce(Surface) -> Router + Send + 'static) -> App {
        App {
            settings: Settings::new(home).hosts(std::env::var("PUBLIC_HOST").unwrap_or_default().split(',').map(str::trim)),
            port,
            pages,
            routes: Box::new(routes),
            alone: None,
            outside: None,
        }
    }
    pub fn alone(mut self, routes: Router) -> App {
        self.alone = Some(routes);
        self
    }
    pub fn outside(mut self, routes: Router) -> App {
        self.outside = Some(routes);
        self
    }
    pub fn with(mut self, change: impl FnOnce(Settings) -> Settings) -> App {
        self.settings = change(self.settings);
        self
    }
    pub fn hosts(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> App {
        self.settings = self.settings.hosts(names);
        self
    }
    pub fn store(mut self, s: impl Store + 'static) -> App {
        self.settings = self.settings.store(s);
        self
    }
    pub fn cache_bytes(mut self, bytes: usize) -> App {
        self.settings = self.settings.cache_bytes(bytes);
        self
    }
    pub fn mount_path(mut self, at: impl Into<String>) -> App {
        self.settings = self.settings.mount_path(at);
        self
    }
    pub fn form_action_origins(mut self, sites: impl IntoIterator<Item = impl Into<String>>) -> App {
        self.settings = self.settings.form_action_origins(sites);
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
    pub fn outline_key(mut self, k: impl Into<Vec<u8>>) -> App {
        self.settings = self.settings.outline_key(k);
        self
    }
}
