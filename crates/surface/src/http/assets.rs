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
    let small = takes(&h, "br");
    for (s, (name, br)) in
        all.iter().flat_map(|s| [(format!("{f}.br"), true), (f.clone(), false)].map(|n| (s, n))).filter(|x| small || !x.1.1)
    {
        let found = match tokio::fs::read(s.0.build.join("assets").join(&name)).await {
            Ok(b) => Some(b),
            Err(_) => match s.0.store.get(&format!("assets/{name}")).await {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("the store did not answer for {name}: {e}");
                    return miss(StatusCode::BAD_GATEWAY);
                }
            },
        };
        if let Some(b) = found {
            let mut r =
                ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, FOREVER), (header::VARY, "accept-encoding")], b).into_response();
            if br {
                r.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
            }
            return r;
        }
    }
    miss(StatusCode::NOT_FOUND)
}
