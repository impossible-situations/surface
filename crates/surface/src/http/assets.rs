use super::{Surface, takes};
use axum::{
  Router,
  extract::{Path, State},
  http::{HeaderMap, HeaderValue, StatusCode, header},
  response::{IntoResponse, Response},
  routing::get,
};
use std::sync::Arc;

const FOREVER: &str = "public, max-age=31536000, immutable";

pub(crate) fn files(of: Vec<Surface>) -> Router {
  Router::new().route("/assets/{f}", get(asset)).with_state(Arc::from(of))
}
async fn asset(State(all): State<Arc<[Surface]>>, Path(f): Path<String>, h: HeaderMap) -> Response {
  let miss = |c: StatusCode| (c, [(header::CACHE_CONTROL, "no-store")]).into_response();
  let Some(end) = f.rsplit('.').next().filter(|_| !f.contains(['/', '\\']) && !f.starts_with('.')) else {
    return miss(StatusCode::NOT_FOUND);
  };
  let kind = match end {
    "css" => "text/css",
    "svg" => "image/svg+xml",
    "woff2" => "font/woff2",
    "js" => "text/javascript",
    _ => return miss(StatusCode::NOT_FOUND),
  };
  let small = end != "woff2" && takes(&h, "br");
  let names: Vec<(String, bool)> = if small { vec![(format!("{f}.br"), true), (f, false)] } else { vec![(f, false)] };
  let answer = |b: Vec<u8>, br: bool| {
    let mut r = ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, FOREVER), (header::VARY, "accept-encoding")], b).into_response();
    if br {
      r.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
    }
    r
  };
  for s in all.iter() {
    for (name, br) in &names {
      if let Ok(b) = tokio::fs::read(s.0.build.join("assets").join(name)).await {
        return answer(b, *br);
      }
    }
  }
  for s in all.iter() {
    for (name, br) in &names {
      match s.0.store.get(&format!("assets/{name}")).await {
        Ok(Some(b)) => return answer(b, *br),
        Ok(None) => {}
        Err(e) => {
          eprintln!("the store did not answer for {name}: {e}");
          return miss(StatusCode::BAD_GATEWAY);
        }
      }
    }
  }
  miss(StatusCode::NOT_FOUND)
}
