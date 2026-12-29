use super::{Surface, guard, takes};
use axum::{
  Router,
  body::Bytes,
  extract::{Path, State},
  http::{HeaderMap, HeaderValue, StatusCode, header},
  middleware,
  response::{IntoResponse, Response},
  routing::get,
};
use std::sync::Arc;

const FOREVER: &str = "public, max-age=31536000, immutable";

pub(crate) fn files(of: Vec<Surface>) -> Router {
  let all: Arc<[Surface]> = Arc::from(of);
  Router::new().route("/assets/{f}", get(asset)).with_state(all.clone()).route_layer(middleware::from_fn_with_state(all, guard::headers))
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
  let br_name = small.then(|| format!("{f}.br"));
  let candidates = br_name.as_deref().map(|n| (n, true)).into_iter().chain(std::iter::once((f.as_str(), false)));
  let answer = |b: Bytes, br: bool| {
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
    let now = s.now();
    for (name, br) in candidates.clone() {
      if let Some(b) = now.assets.get(name) {
        return answer(b.clone(), br);
      }
    }
  }
  for s in all.iter() {
    for (name, br) in candidates.clone() {
      if let Ok(b) = tokio::fs::read(s.0.build.join("assets").join(name)).await {
        return answer(Bytes::from(b), br);
      }
    }
  }
  for s in all.iter() {
    for (name, br) in candidates.clone() {
      match s.0.store.get(&format!("assets/{name}")).await {
        Ok(Some(b)) => return answer(Bytes::from(b), br),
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
    let app = files(vec![s.clone()]);
    let svg = app
      .clone()
      .oneshot(Request::builder().uri("/assets/mark.svg").header(header::HOST, "app.test").body(Body::empty()).unwrap())
      .await
      .unwrap();
    assert_eq!(svg.status(), StatusCode::OK);
    assert_eq!(
      svg.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(),
      "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'"
    );
    assert_eq!(svg.headers().get(header::STRICT_TRANSPORT_SECURITY).unwrap(), "max-age=63072000; includeSubDomains; preload");
    let css = app.oneshot(Request::builder().uri("/assets/app.css").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(css.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(), "default-src 'none'; frame-ancestors 'none'");
    assert!(!css.headers().contains_key(header::STRICT_TRANSPORT_SECURITY));
  }

  #[tokio::test]
  async fn preloaded_assets_are_served_from_memory_including_brotli() {
    let dir = std::env::temp_dir().join(format!("surface-assets-test-{}", std::process::id()));
    let assets_dir = dir.join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();
    std::fs::write(assets_dir.join("app.css"), b"body{color:red}").unwrap();
    std::fs::write(assets_dir.join("app.css.br"), b"compressed").unwrap();
    let s = surface_with(Settings::new("."));
    let mut now = super::super::Now::new(s.now().release.clone(), vec![], vec![], std::collections::BTreeMap::new());
    now.load(&dir);
    *s.0.now.write().unwrap() = Arc::new(now);
    s.0.swapped.store(true, std::sync::atomic::Ordering::Release);
    let _ = std::fs::remove_dir_all(&dir);
    let app = s.around(Router::new());

    let raw = app.clone().oneshot(Request::builder().uri("/assets/app.css").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(raw.status(), StatusCode::OK);
    assert_eq!(raw.headers().get(header::CONTENT_ENCODING), None);
    assert_eq!(axum::body::to_bytes(raw.into_body(), 1024).await.unwrap(), &b"body{color:red}"[..]);

    let br = app
      .oneshot(Request::builder().uri("/assets/app.css").header(header::ACCEPT_ENCODING, "gzip, br").body(Body::empty()).unwrap())
      .await
      .unwrap();
    assert_eq!(br.status(), StatusCode::OK);
    assert_eq!(br.headers().get(header::CONTENT_ENCODING).unwrap(), "br");
    assert_eq!(axum::body::to_bytes(br.into_body(), 1024).await.unwrap(), &b"compressed"[..]);
  }
}
