use crate::{
  App, Ask, Places, Surface,
  cli::{listen, or_stop, within},
  http::{files, headers},
  serve::together,
};
use axum::{Router, middleware};
use std::{
  path::PathBuf,
  sync::{Arc, OnceLock},
};

#[derive(Default, Clone, Debug)]
pub struct Chrome {
  pub head: String,
  pub body: String,
}

pub(crate) type Framing = Arc<dyn Fn(&Ask) -> Chrome + Send + Sync>;
type MakeChrome = Box<dyn FnOnce(&[(&'static str, Surface)]) -> Framing>;

pub struct Sites {
  home: &'static str,
  all: Vec<(&'static str, App)>,
  frame: Option<MakeChrome>,
}
impl Sites {
  pub fn new(home: &'static str) -> Sites {
    Sites { home, all: vec![], frame: None }
  }
  pub fn add(mut self, name: &'static str, app: App) -> Sites {
    self.all.push((name, app));
    self
  }
  pub fn chrome<F: Fn(&Ask) -> Chrome + Send + Sync + 'static>(
    mut self,
    make: impl FnOnce(&[(&'static str, Surface)]) -> F + 'static,
  ) -> Sites {
    self.frame = Some(Box::new(|all| Arc::new(make(all))));
    self
  }

  #[tokio::main]
  pub async fn run(self, port: u16) {
    self.run_async(port).await
  }

  pub async fn run_async(self, port: u16) {
    or_stop(self.go(port).await)
  }

  async fn go(self, port: u16) -> Result<(), String> {
    let act = std::env::args().nth(1).unwrap_or("check".into());
    let places = Places::new(self.home);
    let framing = Arc::new(OnceLock::<Framing>::new());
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
    let mounted = ready.into_iter().map(|(_, s, routes, outside)| (s.clone(), routes(s), outside)).collect();
    let all = router(&every, mounted);
    let on = listen(port).await.map_err(|e| e.to_string())?;
    together(&every, on, all).await.map_err(|e| e.to_string())
  }
}

fn router(every: &[Surface], ready: Vec<(Surface, Router, Option<Router>)>) -> Router {
  let shared = files(every.to_vec()).merge(every[0].health()).layer(every[0].layer());
  let all =
    ready.into_iter().fold(shared, |all: Router, (s, routes, outside)| all.merge(s.around(routes)).merge(outside.unwrap_or_default()));
  all.layer(middleware::from_fn_with_state(Arc::<[Surface]>::from(every.to_vec()), headers))
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::{Settings, http::tests::surface_with};
  use axum::{
    body::Body,
    extract::Request,
    http::{StatusCode, header},
    routing::get,
  };
  use tower::ServiceExt;

  fn site(at: &str) -> Surface {
    let mut s = Settings::new(".");
    (s.at, s.among) = (at.into(), true);
    surface_with(s)
  }

  #[tokio::test]
  async fn unmatched_routes_on_merged_sites_still_carry_security_headers() {
    let (a, b) = (site("/a"), site("/b"));
    let app = router(
      &[a.clone(), b.clone()],
      vec![(a, Router::new().route("/a", get(async || "a")), None), (b, Router::new().route("/b", get(async || "b")), None)],
    );
    let resp = app.oneshot(Request::builder().uri("/nope").header(header::HOST, "app.test").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(resp.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    assert_eq!(resp.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert_eq!(resp.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(), "default-src 'none'; frame-ancestors 'none'");
    assert_eq!(resp.headers().get(header::STRICT_TRANSPORT_SECURITY).unwrap(), "max-age=63072000; includeSubDomains; preload");
  }
}
