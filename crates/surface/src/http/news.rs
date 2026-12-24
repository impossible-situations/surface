use super::{Surface, escape};
use axum::{
    Router,
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use std::{collections::HashMap, time::Duration};

#[derive(Clone, Default)]
pub(crate) struct News {
    pub at: u64,
    pub full: u64,
    pub css: String,
    pub faults: String,
}
pub(super) fn routes(at: &str) -> Router<Surface> {
    Router::new().route(&format!("{at}/dev/next"), get(news)).route(&format!("{at}/dev/layout"), get(sheet))
}
async fn news(State(s): State<Surface>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mut n = s.0.news.clone().expect("only the dev loop has news");
    let seen: u64 = q.get("seen").and_then(|s| s.parse().ok()).unwrap_or(0);
    tokio::select! { _ = tokio::time::timeout(Duration::from_secs(20), n.wait_for(|n| n.at != seen)) => {}, _ = s.stopped() => {} }
    let n = n.borrow().clone();
    (
        [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")],
        serde_json::json!({"at": n.at, "full": n.full, "css": n.css, "faults": n.faults}).to_string(),
    )
        .into_response()
}

async fn sheet(State(s): State<Surface>) -> Response {
    let (ask, script) = (serde_json::to_string(&s.0.config.layout).unwrap(), s.now().release.files["surface.sheet.js"].clone());
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Layout</title><script type=\"module\" src=\"/assets/{script}\"></script></head><body data-layout=\"{}\"></body></html>",
        escape(&ask)
    );
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; script-src 'self'; frame-src 'self'"),
        ],
        html,
    )
        .into_response()
}
