use super::{
  Ask, Surface,
  ask::{REMEMBERED, settled},
  format::{FORMAT, Format},
  said, takes,
};
use axum::{
  body::{Body, HttpBody},
  extract::{Request, State},
  http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
  middleware::Next,
  response::{IntoResponse, Redirect, Response},
};
use std::{
  io::Write as _,
  sync::{Arc, atomic::Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Enc {
  None,
  Br,
  Gzip,
}

fn pick_enc(h: &HeaderMap) -> Enc {
  if !h.contains_key(header::ACCEPT_ENCODING) {
    return Enc::None;
  }
  if takes(h, "br") {
    Enc::Br
  } else if takes(h, "gzip") {
    Enc::Gzip
  } else {
    Enc::None
  }
}

fn should_compress(h: &HeaderMap) -> bool {
  if h.contains_key(header::CONTENT_ENCODING) {
    return false;
  }
  let ct = said(h, header::CONTENT_TYPE);
  !(ct.starts_with("image/") || ct.starts_with("font/") || ct.starts_with("text/event-stream"))
}

fn append_vary_accept_encoding(h: &mut HeaderMap) {
  match h.get(header::VARY).and_then(|v| v.to_str().ok()) {
    None => {
      h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    }
    Some(cur)
      if cur.eq_ignore_ascii_case("accept-encoding") || cur.split(',').any(|p| p.trim().eq_ignore_ascii_case("accept-encoding")) => {}
    Some("accept") => {
      h.insert(header::VARY, HeaderValue::from_static("accept, accept-encoding"));
    }
    Some("cookie") => {
      h.insert(header::VARY, HeaderValue::from_static("cookie, accept-encoding"));
    }
    Some(cur) => {
      if let Ok(v) = HeaderValue::from_str(&format!("{cur}, accept-encoding")) {
        h.insert(header::VARY, v);
      }
    }
  }
}

fn compress_brotli(input: &[u8]) -> Option<Vec<u8>> {
  use brotli::enc::{
    BrotliEncoderParams, StandardAlloc,
    encode::{BrotliEncoderDestroyInstance, BrotliEncoderOperation, BrotliEncoderStateStruct},
  };
  let lgwin = if input.len() <= 4_096 {
    12
  } else if input.len() <= 16_384 {
    14
  } else if input.len() <= 65_536 {
    16
  } else if input.len() <= 262_144 {
    18
  } else {
    20
  };
  let mut state = BrotliEncoderStateStruct::new(StandardAlloc::default());
  state.params = BrotliEncoderParams { quality: 4, lgwin, ..Default::default() };
  let mut out = vec![0u8; (input.len() / 2 + 256).max(512)];
  let mut in_off = 0usize;
  let mut avail_in = input.len();
  let mut out_off = 0usize;
  let mut total_out = Some(0usize);
  let mut ok = true;
  loop {
    let mut avail_out = out.len() - out_off;
    if avail_out == 0 {
      out.resize(out.len() * 2, 0);
      avail_out = out.len() - out_off;
    }
    if !state.compress_stream(
      BrotliEncoderOperation::BROTLI_OPERATION_FINISH,
      &mut avail_in,
      input,
      &mut in_off,
      &mut avail_out,
      &mut out,
      &mut out_off,
      &mut total_out,
      &mut |_, _, _, _| (),
    ) || state.allocation_failed()
    {
      ok = false;
      break;
    }
    if state.is_finished() {
      break;
    }
  }
  BrotliEncoderDestroyInstance(&mut state);
  if !ok {
    return None;
  }
  out.truncate(out_off);
  Some(out)
}

async fn maybe_compress(mut a: Response, enc: Enc) -> Response {
  if enc == Enc::None || !should_compress(a.headers()) {
    return a;
  }
  let Some(len) = a.body().size_hint().exact() else {
    return a;
  };
  if len <= 256 {
    return a;
  }
  let body = std::mem::replace(a.body_mut(), Body::empty());
  let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
    return a;
  };
  let encoded = match enc {
    Enc::Br => compress_brotli(&bytes).map(|out| (out, HeaderValue::from_static("br"))),
    Enc::Gzip => {
      let mut z = flate2::write::GzEncoder::new(Vec::with_capacity(bytes.len() / 2 + 32), flate2::Compression::new(4));
      if z.write_all(&bytes).is_ok()
        && let Ok(out) = z.finish()
      {
        Some((out, HeaderValue::from_static("gzip")))
      } else {
        None
      }
    }
    Enc::None => None,
  };
  match encoded {
    Some((out, val)) => {
      let headers = a.headers_mut();
      headers.remove(header::CONTENT_LENGTH);
      headers.insert(header::CONTENT_ENCODING, val);
      append_vary_accept_encoding(headers);
      *a.body_mut() = Body::from(out);
    }
    None => {
      *a.body_mut() = Body::from(bytes);
    }
  }
  a
}

pub(super) fn host(h: &HeaderMap) -> &str {
  said(h, header::HOST)
}
fn split_host(at: &str) -> (&str, Option<&str>) {
  if let Some(after) = at.strip_prefix('[') {
    if let Some(end) = after.find(']') {
      let name = &at[..end + 2];
      let rest = &at[end + 2..];
      return match rest {
        "" => (name, None),
        _ => rest.strip_prefix(':').map_or((at, None), |p| (name, Some(p))),
      };
    }
    return (at, None);
  }
  at.split_once(':').map_or((at, None), |(n, p)| (n, Some(p)))
}
fn valid_port(port: Option<&str>) -> bool {
  port.is_none_or(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}
impl Surface {
  pub(super) fn public(&self, h: &HeaderMap) -> bool {
    let at = host(h);
    let bare = at.strip_suffix(":443").unwrap_or(at);
    self.0.hosts.iter().any(|n| n.eq_ignore_ascii_case(at) || n.eq_ignore_ascii_case(bare))
  }
  pub(super) fn origin(&self, h: &HeaderMap) -> String {
    let at = host(h);
    if self.public(h) {
      let bare = at.strip_suffix(":443").unwrap_or(at);
      return format!("https://{}", bare.to_ascii_lowercase());
    }
    let (name, port) = split_host(at);
    if (name.eq_ignore_ascii_case("localhost") || matches!(name, "127.0.0.1" | "[::1]")) && valid_port(port) {
      format!("http://{}", at.to_ascii_lowercase())
    } else {
      "http://127.0.0.1".into()
    }
  }
  fn allowed_dev_host(&self, h: &HeaderMap) -> bool {
    let at = host(h);
    if at.is_empty() {
      return true;
    }
    let (name, port) = split_host(at);
    valid_port(port)
      && (name.eq_ignore_ascii_case("localhost")
        || matches!(name, "127.0.0.1" | "[::1]")
        || self.0.hosts.iter().any(|n| n.eq_ignore_ascii_case(at) || n.eq_ignore_ascii_case(name)))
  }
}
const EVERY: [(HeaderName, HeaderValue); 7] = [
  (header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
  (header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin")),
  (HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin")),
  (HeaderName::from_static("cross-origin-resource-policy"), HeaderValue::from_static("same-origin")),
  (HeaderName::from_static("permissions-policy"), HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()")),
  (header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
  (header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'")),
];

pub(super) fn safe(m: &Method) -> bool {
  matches!(*m, Method::GET | Method::HEAD)
}

pub(super) fn local_path(path: &str) -> bool {
  path.starts_with('/') && !path.starts_with("//") && !path.starts_with("/\\") && !path.bytes().any(|b| b.is_ascii_control())
}

fn has_format_param(location: &str) -> bool {
  let before_hash = location.split('#').next().unwrap_or(location);
  before_hash.split_once('?').is_some_and(|(_, q)| q.split('&').any(|p| p.split_once('=').is_some_and(|(k, _)| k == FORMAT)))
}

fn finish(mut a: Response, strict: bool) -> Response {
  for (name, value) in EVERY {
    a.headers_mut().entry(name).or_insert(value);
  }
  if strict {
    a.headers_mut()
      .entry(header::STRICT_TRANSPORT_SECURITY)
      .or_insert(HeaderValue::from_static("max-age=63072000; includeSubDomains; preload"));
  }
  a
}

pub(crate) async fn headers(State(all): State<Arc<[Surface]>>, r: Request, next: Next) -> Response {
  let strict = all.iter().any(|s| s.0.news.is_none() && s.public(r.headers()));
  finish(next.run(r).await, strict)
}

pub(super) async fn guard(State(s): State<Surface>, mut r: Request, next: Next) -> Response {
  let strict = s.0.news.is_none() && s.public(r.headers());
  let enc = pick_enc(r.headers());
  let path = r.uri().path();
  if path.starts_with("/assets/") || matches!(path, "/healthz/alive" | "/healthz/ready") {
    return finish(next.run(r).await, strict);
  }
  if s.0.news.is_some() && !s.allowed_dev_host(r.headers()) {
    return finish(StatusCode::FORBIDDEN.into_response(), strict);
  }
  let safe = safe(r.method());
  if !safe && said(r.headers(), "sec-fetch-site") != "same-origin" {
    return finish(StatusCode::FORBIDDEN.into_response(), strict);
  }
  let (format, uri) = Format::split(r.uri());
  if format == Format::Patch
    && safe
    && matches!(said(r.headers(), "sec-fetch-dest"), "document" | "iframe" | "frame" | "embed" | "object" | "fencedframe")
  {
    let to = uri.to_string();
    return finish(if local_path(&to) { Redirect::to(&to).into_response() } else { StatusCode::BAD_REQUEST.into_response() }, strict);
  }
  *r.uri_mut() = uri;
  let ask = Ask::new(s, &r, format);
  r.extensions_mut().insert(ask.clone());
  let mut a = settled(next.run(r).await, &ask);
  if ask.state.wrote.load(Ordering::Relaxed)
    && let Some(m) = ask.mine()
    && let Ok(c) = HeaderValue::from_str(&format!(
      "{}={}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{}",
      ask.surface.0.mine_cookie,
      m.text(),
      REMEMBERED.as_secs(),
      if strict { "; Secure" } else { "" }
    ))
  {
    a.headers_mut().append(header::SET_COOKIE, c);
  }
  if a.status().is_redirection()
    && let Some(to) = a.headers().get(header::LOCATION).and_then(|l| l.to_str().ok()).filter(|l| local_path(l) && !has_format_param(l))
    && let Ok(to) = HeaderValue::from_str(&format.on(to))
  {
    a.headers_mut().insert(header::LOCATION, to);
  }
  if cfg!(feature = "tools")
    && let Ok(v) = HeaderValue::from_str(&ask.state.own.tally.said())
  {
    a.headers_mut().append("server-timing", v);
  }
  let a = finish(a, strict);
  maybe_compress(a, enc).await
}

#[cfg(test)]
mod tests {
  use super::super::{
    News,
    tests::{surface, surface_dev},
  };
  use super::*;
  use axum::{Router, body::Body, routing::get};
  use tower::ServiceExt;

  fn head(h: &str) -> HeaderMap {
    HeaderMap::from_iter([(header::HOST, HeaderValue::from_str(h).unwrap())])
  }

  #[test]
  fn a_policy_names_only_hosts_the_app_knows() {
    let s = surface();
    let from = |h: &str| s.origin(&head(h));
    assert_eq!(
      [
        from("app.test"),
        from("APP.TEST:443"),
        from("localhost:4400"),
        from("127.0.0.1:80"),
        from("[::1]:4400"),
        from("[::1]"),
        from("evil.test"),
        from("localhost:80;x"),
        from("[::1]:80;x"),
      ],
      [
        "https://app.test",
        "https://app.test",
        "http://localhost:4400",
        "http://127.0.0.1:80",
        "http://[::1]:4400",
        "http://[::1]",
        "http://127.0.0.1",
        "http://127.0.0.1",
        "http://127.0.0.1",
      ]
    );
    assert!(s.public(&head("app.test")) && s.public(&head("APP.TEST:443")) && !s.public(&head("app.test:8443")));
  }

  #[test]
  fn local_path_rejects_control_characters_and_open_redirects() {
    for good in ["/", "/a/b?x=1", "/path#top"] {
      assert!(local_path(good), "{good}");
    }
    for bad in ["//evil.test", "/\\evil.test", "https://evil.test", "/a\r\nb", "/a\0b", "/a\tb"] {
      assert!(!local_path(bad), "{bad}");
    }
  }

  #[tokio::test]
  async fn dev_mode_rejects_unknown_hosts_and_keeps_hsts_off() {
    let (_, rx) = tokio::sync::watch::channel(News::default());
    let s = surface_dev(rx);
    let app = s.around(Router::new().route("/ok", get(async |ask: Ask| if ask.is_secure() { "secure" } else { "plain" })));
    for (host, want) in [
      (None, StatusCode::OK),
      (Some("localhost:4400"), StatusCode::OK),
      (Some("127.0.0.1:4400"), StatusCode::OK),
      (Some("[::1]:4400"), StatusCode::OK),
      (Some("APP.TEST:4400"), StatusCode::OK),
      (Some("evil.test"), StatusCode::FORBIDDEN),
      (Some("evil.test:4400"), StatusCode::FORBIDDEN),
    ] {
      let mut req = Request::builder().uri("/ok");
      if let Some(h) = host {
        req = req.header(header::HOST, h);
      }
      let resp = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
      assert_eq!(resp.status(), want, "{host:?}");
      assert!(!resp.headers().contains_key(header::STRICT_TRANSPORT_SECURITY), "{host:?}");
      if want == StatusCode::OK {
        let body = axum::body::to_bytes(resp.into_body(), 1024).await.unwrap();
        assert_eq!(&body[..], b"plain");
      }
    }
  }

  #[tokio::test]
  async fn security_headers_and_patch_navigation_guard_hold() {
    let s = surface();
    let app = s.around(Router::new().route("/page", get(async || "hi")));
    let resp =
      app.clone().oneshot(Request::builder().uri("/page").header(header::HOST, "APP.TEST:443").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(resp.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert_eq!(resp.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(), "default-src 'none'; frame-ancestors 'none'");
    assert_eq!(resp.headers().get(header::STRICT_TRANSPORT_SECURITY).unwrap(), "max-age=63072000; includeSubDomains; preload");

    for dest in ["document", "iframe", "frame", "embed", "object", "fencedframe"] {
      let resp = app
        .clone()
        .oneshot(Request::builder().uri("/page?a=1&_format=patch").header("sec-fetch-dest", dest).body(Body::empty()).unwrap())
        .await
        .unwrap();
      assert_eq!(resp.status(), StatusCode::SEE_OTHER, "{dest}");
      assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/page?a=1", "{dest}");
    }

    let health = s.health();
    let pub_health = health
      .clone()
      .oneshot(Request::builder().uri("/healthz/ready").header(header::HOST, "app.test").body(Body::empty()).unwrap())
      .await
      .unwrap();
    assert_eq!(pub_health.status(), StatusCode::OK);
    assert_eq!(pub_health.headers().get(header::REFERRER_POLICY).unwrap(), "strict-origin-when-cross-origin");
    assert_eq!(pub_health.headers().get(header::STRICT_TRANSPORT_SECURITY).unwrap(), "max-age=63072000; includeSubDomains; preload");
    let local_health = health.oneshot(Request::builder().uri("/healthz/ready").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(local_health.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    assert!(!local_health.headers().contains_key(header::STRICT_TRANSPORT_SECURITY));
  }
}
