use crate::{
    App, Ask, Places, Surface,
    cli::{listen, together, within},
    http::files,
};
use axum::{Router, http::StatusCode, routing::get};
use std::{path::PathBuf, sync::Arc};

/// What an outer program puts around every page of a site, before the page's own markup.
#[derive(Default)]
pub struct Frame {
    pub head: String,
    pub body: String,
}

/// Several apps served as one, each with its own views, styles, scripts and releases. An address belongs to one of them.
type MakeFrame = Box<dyn FnOnce(&[(&'static str, Surface)]) -> crate::Framing>;

pub struct Sites {
    home: &'static str,
    all: Vec<(&'static str, App)>,
    frame: Option<MakeFrame>,
}
impl Sites {
    pub fn new(home: &'static str) -> Sites {
        Sites { home, all: vec![], frame: None }
    }
    pub fn add(mut self, name: &'static str, app: App) -> Sites {
        self.all.push((name, app));
        self
    }
    /// Made once every site is ready, so it can draw with any of them.
    pub fn frame<F: Fn(&Ask) -> Frame + Send + Sync + 'static>(
        mut self,
        make: impl FnOnce(&[(&'static str, Surface)]) -> F + 'static,
    ) -> Sites {
        self.frame = Some(Box::new(|all| Arc::new(make(all))));
        self
    }

    #[tokio::main]
    pub async fn run(self, port: u16) {
        if let Err(e) = self.go(port).await {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }

    async fn go(self, port: u16) -> Result<(), String> {
        let act = std::env::args().nth(1).unwrap_or("check".into());
        let places = Places::new(self.home);
        let framing = Arc::new(std::sync::OnceLock::<crate::Framing>::new());
        let mut rest = vec![];
        let mut starting = vec![];
        for (name, app) in self.all {
            let App { mut settings, pages, routes, outside, .. } = app;
            let own = Places {
                source: PathBuf::from(settings.home),
                build: places.build.join(name),
                store: places.store.join(name),
                libraries: settings.libraries.clone(),
            };
            (settings.at, settings.among) = (format!("/{name}"), true);
            let f = framing.clone();
            settings.frame = Some(Arc::new(move |ask| f.get().map(|f| f(ask)).unwrap_or_default()));
            let act = act.clone();
            starting.push(tokio::spawn(async move { within(own, settings, pages, &act).await }));
            rest.push((name, routes, outside));
        }
        let (mut ready, mut bad) = (vec![], vec![]);
        for (starting, (name, routes, outside)) in starting.into_iter().zip(rest) {
            match starting.await.map_err(|e| e.to_string())? {
                Ok(Some(s)) => ready.push((name, s, routes, outside)),
                Ok(None) => {}
                Err(e) => bad.push(format!("{name}\n{e}")),
            }
        }
        if !bad.is_empty() {
            return Err(bad.join("\n\n"));
        }
        if ready.is_empty() {
            return Ok(());
        }
        let named: Vec<_> = ready.iter().map(|r| (r.0, r.1.clone())).collect();
        if let Some(f) = self.frame {
            let _ = framing.set(f(&named));
        }
        let every: Vec<Surface> = named.into_iter().map(|n| n.1).collect();
        let well = every.clone();
        let health = get(move || async move {
            let mut all = StatusCode::OK;
            for s in &well {
                all = all.max(s.health()().await)
            }
            all
        });
        let all = ready.into_iter().fold(files(every.clone()).route("/healthz", health), |all: Router, (_, s, routes, outside)| {
            all.merge(s.around(routes(s.clone()))).merge(outside.unwrap_or_default())
        });
        let on = listen(port).await.map_err(|e| e.to_string())?;
        together(&every, on, all).await.map_err(|e| e.to_string())
    }
}
