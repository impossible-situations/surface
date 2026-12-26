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
  let svg = end == "svg";
  let small = end != "woff2" && takes(&h, "br");
  let names: Vec<(String, bool)> = if small { vec![(format!("{f}.br"), true), (f, false)] } else { vec![(f, false)] };
  let answer = |b: Vec<u8>, br: bool| {
    let mut r = ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, FOREVER), (header::VARY, "accept-encoding")], b).into_response();
    if svg {
      r.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'"),
      );
    }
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

#[cfg(test)]
mod tests {
  use super::super::tests::surface_with;
  use super::*;
  use crate::{
    Settings,
    store::{Soon, Store},
  };
  use axum::{body::Body, extract::Request};
  use tower::ServiceExt;

  struct Mem;
  impl Store for Mem {
    fn get<'a>(&'a self, key: &'a str) -> Soon<'a, Option<Vec<u8>>> {
      Box::pin(async move {
        Ok(match key {
          "assets/mark.svg" => Some(b"<svg/>".to_vec()),
          "assets/app.css" => Some(b"body{}".to_vec()),
          _ => None,
        })
      })
    }
    fn put<'a>(&'a self, _: &'a str, _: &'a [u8]) -> Soon<'a, ()> {
      Box::pin(async { Ok(()) })
    }
  }

  #[tokio::test]
  async fn svg_assets_carry_inline_style_csp_without_scripts() {
    let s = surface_with(Settings::new(".").store(Mem));
    let app = files(vec![s.clone()]).layer(s.layer());
    let svg = app.clone().oneshot(Request::builder().uri("/assets/mark.svg").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(svg.status(), StatusCode::OK);
    assert_eq!(
      svg.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(),
      "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'"
    );
    let css = app.oneshot(Request::builder().uri("/assets/app.css").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(css.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(), "default-src 'none'; frame-ancestors 'none'");
  }
}
