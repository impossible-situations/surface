use super::{Ask, Format, OWN, Patch, SHARED, guard::host, guard::local_path, patch::print, push_escaped, said, vary};
use crate::{held::Drawn, live};
use axum::{
  http::{HeaderValue, StatusCode, header},
  response::{IntoResponse, Redirect, Response},
};
use base64::Engine;
use memchr::memmem::Finder;
use sha2::Digest;
use std::{
  cell::RefCell,
  fmt::Write,
  sync::{Arc, LazyLock},
};
use surface_view::View;

static ISLAND_FINDER: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new("data-island=\""));

#[derive(Default, Clone, Debug)]
pub struct Document {
  pub title: String,
  pub kind: &'static str,
  pub sheet: Option<String>,
  pub shared: bool,
  pub attrs: Vec<(&'static str, String)>,
  pub head: String,
  pub body: String,
  pub meta: Vec<(&'static str, String)>,
  pub canonical: String,
  pub live: bool,
  pub about: Option<serde_json::Value>,
  pub allow_frames: bool,
  pub allow_embedding: bool,
}
impl Document {
  pub fn titled(title: impl Into<String>) -> Document {
    Document { title: title.into(), ..Default::default() }
  }
  pub fn kind(mut self, kind: &'static str) -> Document {
    self.kind = kind;
    self
  }
  pub fn sheet(mut self, sheet: impl Into<String>) -> Document {
    self.sheet = Some(sheet.into());
    self
  }
  pub fn shared(mut self) -> Document {
    self.shared = true;
    self
  }
  pub fn live(mut self) -> Document {
    self.live = true;
    self
  }
  pub fn canonical(mut self, url: impl Into<String>) -> Document {
    self.canonical = url.into();
    self
  }
  pub fn meta(mut self, name: &'static str, content: impl Into<String>) -> Document {
    self.meta.push((name, content.into()));
    self
  }
  pub fn attr(mut self, name: &'static str, value: impl Into<String>) -> Document {
    self.attrs.push((name, value.into()));
    self
  }
  pub fn head(mut self, html: impl Into<String>) -> Document {
    self.head.push_str(&html.into());
    self
  }
  pub fn body(mut self, html: impl Into<String>) -> Document {
    self.body.push_str(&html.into());
    self
  }
  pub fn about(mut self, json_ld: serde_json::Value) -> Document {
    self.about = Some(json_ld);
    self
  }
  pub fn allow_frames(mut self) -> Document {
    self.allow_frames = true;
    self
  }
  pub fn allow_embedding(mut self) -> Document {
    self.allow_embedding = true;
    self
  }
}

impl Ask {
  pub fn wants_markdown(&self) -> bool {
    self.format == Format::Markdown || said(&self.headers, header::ACCEPT).contains("text/markdown")
  }
  pub fn markdown(&self, text: String) -> Response {
    self.markdown_as(text, false)
  }
  pub fn markdown_shared(&self, text: String) -> Response {
    self.markdown_as(text, true)
  }
  fn markdown_as(&self, text: String, shared: bool) -> Response {
    let vary = if shared { "accept" } else { "accept, cookie" };
    if self.format == Format::Markdown {
      let cache = if shared && self.surface.0.news.is_none() { SHARED } else { OWN };
      return ([(header::CONTENT_TYPE, "text/markdown; charset=utf-8"), (header::CACHE_CONTROL, cache), (header::VARY, vary)], text)
        .into_response();
    }
    if !local_path(&self.path) {
      return StatusCode::BAD_REQUEST.into_response();
    }
    ([(header::CACHE_CONTROL, "no-store"), (header::VARY, vary)], Redirect::temporary(&Format::Markdown.on(&self.path))).into_response()
  }
  pub fn page(&self, regions: &[(&str, View)], d: Document) -> Response {
    if self.patch {
      let answer = self.answer().of(d.kind).shared(d.shared).title(&d.title);
      return regions.iter().fold(answer, Patch::drawn).send();
    }
    let drawn: Vec<_> = regions.iter().map(|(id, v)| (*id, Drawn::new(v.as_str()))).collect();
    self.whole(drawn.iter().map(|(id, d)| (*id, d)), "", d)
  }
  pub(crate) fn whole<'r>(
    &self,
    regions: impl Iterator<Item = (&'r str, &'r Drawn<'r>)> + Clone,
    inside: &str,
    mut d: Document,
  ) -> Response {
    let held: Vec<String> = if d.shared {
      vec![]
    } else {
      regions
        .clone()
        .filter_map(|(id, v)| Some(format!("{id}={}", self.fingerprint(id, v, None)?.0)))
        .chain((!inside.is_empty()).then(|| inside.into()))
        .collect()
    };
    if !held.is_empty() {
      d.attrs.push(("data-holds", held.join(",")))
    }
    let mut follow = false;
    if d.live && !self.now.release.imports.contains_key("@surface/follow") {
      eprintln!("{} is live, and nothing in the browser follows it: add `follow` to the modules in surface.json", self.path)
    } else if d.live && held.iter().any(|h| h.contains('~')) {
      follow = true;
    }
    if let Some(shown) = &self.surface.0.shown {
      for (_, v) in regions.clone() {
        shown.remember(self.address(), &v.html);
      }
      if !d.body.is_empty() {
        shown.remember(self.address(), &d.body);
      }
    }
    self.assemble(regions.map(|r| &*r.1.html), &d, follow)
  }
  pub(crate) fn fingerprint(&self, id: &str, v: &Drawn<'_>, had: Option<&str>) -> Option<(String, Option<Arc<str>>)> {
    let receipt = self.state.receipts.lock().unwrap().get(id).cloned().unwrap_or_default();
    let sent = self.surface.0.held.send(v, had.map(print), !receipt.is_empty())?;
    let is = sent.is + &receipt;
    self.state.sent.lock().unwrap().push((id.into(), is.clone()));
    Some((is, sent.short))
  }
  pub(crate) fn peek_fingerprint(&self, id: &str, v: &Drawn<'_>) -> Option<String> {
    let receipt = self.state.receipts.lock().unwrap().get(id).cloned().unwrap_or_default();
    let sent = self.surface.0.held.send(v, None, !receipt.is_empty())?;
    Some(sent.is + &receipt)
  }
  pub fn refuse(&self, regions: &[(&str, View)], mut d: Document) -> Response {
    if self.patch {
      let answer = self.answer().of(d.kind).title(&d.title);
      return regions.iter().fold(answer, Patch::drawn).refused().send();
    }
    d.shared = false;
    let mut r = self.page(regions, d);
    *r.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
    r
  }

  pub fn document(&self, d: Document) -> Response {
    self.assemble(std::iter::empty(), &d, false)
  }

  fn assemble<'r>(&self, regions: impl Iterator<Item = &'r str> + Clone, d: &Document, follow: bool) -> Response {
    let (now, inner) = (&self.now, &self.surface.0);
    let kind = if now.maps.contains_key(d.kind) {
      d.kind
    } else {
      eprintln!("{} is of the kind `{}`, which surface.json does not list under `kinds`", self.path, d.kind);
      ""
    };
    let kind_head = &now.maps[kind];
    let (first, first_hash) = inner.remembers.as_ref().filter(|_| d.shared).map_or(("", ""), |(s, h)| (s.as_str(), h.as_str()));
    let face = if d.sheet.is_none() { now.face_preload.as_str() } else { "" };
    let extra = if inner.news.is_some() { now.dev_script.as_str() } else { "" };
    let frame = inner.frame.as_ref().filter(|_| !d.allow_embedding).map(|f| f(self)).unwrap_or_default();
    let regions_len: usize = regions.clone().map(str::len).sum();
    let cap = 256
      + d.title.len()
      + first.len()
      + face.len()
      + now.app_css_href.len()
      + now.favicon_link.len()
      + d.head.len()
      + frame.head.len()
      + kind_head.map_script.len()
      + extra.len()
      + kind_head.loader_script.len()
      + regions_len
      + d.body.len()
      + frame.body.len()
      + if follow { 128 } else { 0 };
    let mut html = String::with_capacity(cap);
    html.push_str("<!doctype html><html lang=\"");
    html.push_str(&inner.lang);
    html.push_str("\" data-build=\"");
    html.push_str(&now.release.id);
    html.push('"');
    if let Some(n) = &inner.news {
      let _ = write!(html, " data-dev=\"{}\" data-from=\"{}\"", n.borrow().at, inner.at);
    }
    if !d.shared {
      for (name, value) in inner.config.remembers.attrs(&self.headers) {
        html.push_str(" data-");
        html.push_str(name);
        html.push_str("=\"");
        html.push_str(value);
        html.push('"');
      }
    }
    for (k, v) in &d.attrs {
      html.push(' ');
      html.push_str(k);
      if !v.is_empty() {
        html.push_str("=\"");
        push_escaped(v, &mut html);
        html.push('"');
      }
    }
    if !kind.is_empty() {
      html.push_str(" data-kind=\"");
      html.push_str(kind);
      html.push('"');
    }
    html.push_str("><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>");
    push_escaped(&d.title, &mut html);
    html.push_str("</title>");
    html.push_str(first);
    html.push_str(face);
    html.push_str("<link rel=\"stylesheet\" href=\"");
    match d.sheet.as_deref() {
      Some(s) => {
        push_escaped(s, &mut html);
        html.push_str("\">");
      }
      None => {
        html.push_str(&now.app_css_href);
        html.push_str("\" data-sheet>");
      }
    }
    for (k, v) in &d.meta {
      if !v.is_empty() {
        html.push_str("<meta ");
        html.push_str(if k.starts_with("og:") { "property" } else { "name" });
        html.push_str("=\"");
        html.push_str(k);
        html.push_str("\" content=\"");
        push_escaped(v, &mut html);
        html.push_str("\">");
      }
    }
    html.push_str(&now.favicon_link);
    if !d.canonical.is_empty() {
      html.push_str("<link rel=\"canonical\" href=\"");
      push_escaped(&d.canonical, &mut html);
      html.push_str("\">");
    }
    if let Some(a) = &d.about {
      html.push_str("<script type=\"application/ld+json\">");
      let json = a.to_string();
      if json.contains('<') {
        html.push_str(&json.replace('<', "\\u003c"));
      } else {
        html.push_str(&json);
      }
      html.push_str("</script>");
    }
    html.push_str(&d.head);
    html.push_str(&frame.head);
    html.push_str(&kind_head.map_script);
    html.push_str(extra);
    html.push_str(&kind_head.loader_script);
    idle_preloads(regions.clone(), &d.body, &now.release.imports, follow, &mut html);
    html.push_str("</head><body>");
    for r in regions {
      html.push_str(r);
    }
    html.push_str(&d.body);
    if follow {
      html.push_str("<div data-island=\"@surface/follow\" data-load=\"idle\" data-at=\"");
      html.push_str(&inner.at);
      html.push_str(live::AT);
      html.push_str("\" hidden></div>");
    }
    html.push_str(&frame.body);
    html.push_str("</body></html>");
    let same = inner.news.is_some() || d.allow_embedding;
    let csp = cached_policy(inner.id, now.id, host(&self.headers), kind, !first_hash.is_empty(), same, d.allow_frames, || {
      policy(
        &self.surface.origin(&self.headers),
        &kind_head.map_hash,
        first_hash,
        &inner.config.styles,
        &inner.leads,
        if same { "'self'" } else { "'none'" },
        d.allow_frames,
      )
    });
    (
      [
        (header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
        (header::CACHE_CONTROL, HeaderValue::from_static(if d.shared && inner.news.is_none() { SHARED } else { OWN })),
        (header::VARY, HeaderValue::from_static(vary(d.shared))),
        (header::X_FRAME_OPTIONS, HeaderValue::from_static(if same { "SAMEORIGIN" } else { "DENY" })),
        (header::CONTENT_SECURITY_POLICY, csp),
      ],
      html,
    )
      .into_response()
  }
}

struct CspEntry {
  surface_id: u64,
  now_id: u64,
  host: String,
  kind: &'static str,
  flags: u8,
  value: HeaderValue,
}

thread_local! {
  static CSP_CACHE: RefCell<Vec<CspEntry>> = const { RefCell::new(Vec::new()) };
}

#[allow(clippy::too_many_arguments)]
fn cached_policy(
  surface_id: u64,
  now_id: u64,
  host_hdr: &str,
  kind: &'static str,
  has_first: bool,
  same: bool,
  frames: bool,
  build: impl FnOnce() -> String,
) -> HeaderValue {
  let flags = (has_first as u8) | ((same as u8) << 1) | ((frames as u8) << 2);
  CSP_CACHE.with(|cell| {
    let mut cache = cell.borrow_mut();
    if let Some(e) =
      cache.iter().find(|e| e.surface_id == surface_id && e.now_id == now_id && e.flags == flags && e.kind == kind && e.host == host_hdr)
    {
      return e.value.clone();
    }
    let val = HeaderValue::from_str(&build()).expect("valid csp header");
    if cache.len() >= 8 {
      cache.remove(0);
    }
    cache.push(CspEntry { surface_id, now_id, host: host_hdr.to_owned(), kind, flags, value: val.clone() });
    val
  })
}

fn idle_preloads<'a, 'r: 'a>(
  regions: impl Iterator<Item = &'r str>,
  body: &'a str,
  imports: &'a std::collections::BTreeMap<String, String>,
  follow: bool,
  out: &mut String,
) {
  let finder = &*ISLAND_FINDER;
  let mut seen: Vec<&'a str> = Vec::new();
  let mut add = |href: &'a str| {
    if href.starts_with("/assets/") && !href.contains(['<', '>', '"']) && !seen.contains(&href) {
      seen.push(href);
      out.push_str("<link rel=\"modulepreload\" href=\"");
      out.push_str(href);
      out.push_str("\">");
    }
  };
  let mut scan = |mut s: &'a str| {
    while let Some(i) = finder.find(s.as_bytes()) {
      s = &s[i + 13..];
      let Some((names, rest)) = s.split_once('"') else { break };
      let end = rest.find('>').unwrap_or(rest.len());
      if rest[..end].contains(" data-load=\"idle\"") {
        for name in names.split(' ') {
          add(imports.get(name).map_or(name, String::as_str));
        }
      }
      s = &rest[end..];
    }
  };
  for r in regions {
    scan(r);
  }
  scan(body);
  if follow && let Some(href) = imports.get("@surface/follow") {
    add(href);
  }
}

pub(crate) fn seal(script: &str) -> String {
  base64::prelude::BASE64_STANDARD.encode(sha2::Sha256::digest(script.as_bytes()))
}
fn policy(at: &str, map: &str, first: &str, styles: &[String], leads: &[String], framed: &str, frames: bool) -> String {
  let mut out = String::with_capacity(280 + at.len() * (3 + styles.len()) + map.len() + first.len());
  out.push_str("default-src 'none'; script-src ");
  out.push_str(at);
  out.push_str("/assets/ 'sha256-");
  out.push_str(map);
  out.push('\'');
  out.push_str(first);
  out.push_str("; style-src ");
  out.push_str(at);
  out.push_str("/assets/");
  for s in styles {
    out.push(' ');
    out.push_str(at);
    out.push_str(s);
  }
  out.push_str("; connect-src 'self'; img-src 'self'; font-src ");
  out.push_str(at);
  out.push_str("/assets/; form-action 'self'");
  for l in leads {
    out.push(' ');
    out.push_str(l);
  }
  out.push_str("; base-uri 'none'; ");
  if frames {
    out.push_str("frame-src 'self'; ");
  }
  out.push_str("frame-ancestors ");
  out.push_str(framed);
  out.push_str("; require-trusted-types-for 'script'; trusted-types surface");
  out
}

#[cfg(test)]
mod tests {
  use super::super::tests::{surface, surface_with};
  use super::*;
  use crate::{Chrome, Settings};
  use axum::{Router, body::Body, extract::Request, routing::get};
  use tower::ServiceExt;

  #[tokio::test]
  async fn documents_order_frame_after_body_and_match_frame_options_to_policy() {
    let mut settings = Settings::new(".");
    settings.frame = Some(Arc::new(|_| Chrome { head: String::new(), body: "<aside>dock</aside>".into() }));
    let s = surface_with(settings);
    let app = s.around(
      Router::new()
        .route("/page", get(async |ask: Ask| ask.document(Document::titled("Page").body("<main><h1>Hi</h1></main>"))))
        .route("/embed", get(async |ask: Ask| ask.document(Document::titled("Embed").allow_embedding().body("<main/>")))),
    );
    let resp = app.clone().oneshot(Request::builder().uri("/page").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(resp.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    let html = String::from_utf8(axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    assert!(html.find("<main><h1>Hi</h1></main>").unwrap() < html.find("<aside>dock</aside>").unwrap(), "{html}");

    let embed = app.oneshot(Request::builder().uri("/embed").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(embed.headers().get(header::X_FRAME_OPTIONS).unwrap(), "SAMEORIGIN");
  }

  #[tokio::test]
  async fn idle_islands_emit_modulepreload_after_importmap_while_lazy_ones_do_not() {
    let mut settings = Settings::new(".");
    settings.frame =
      Some(Arc::new(|_| Chrome { head: String::new(), body: r#"<x-bar data-island="/assets/bar.1.js" data-load="idle"></x-bar>"#.into() }));
    let s = surface_with(settings);
    let body = concat!(
      r#"<div data-island="/assets/fill.1.js /assets/room.1.js" data-load="idle"></div>"#,
      r#"<span data-island="/assets/fill.1.js" class="x" data-load="idle"></span>"#,
      r#"<div data-island="/assets/visible.1.js" data-load="visible"></div>"#,
      r#"<x-menu data-island="/assets/menu.1.js"></x-menu>"#,
    );
    let app = s.around(Router::new().route("/p", get(async move |ask: Ask| ask.document(Document::titled("P").body(body)))));
    let resp = app.oneshot(Request::builder().uri("/p").body(Body::empty()).unwrap()).await.unwrap();
    let html = String::from_utf8(axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    let map = html.find("type=\"importmap\"").unwrap();
    let head_end = html.find("</head>").unwrap();
    let head = &html[..head_end];
    assert_eq!(head.matches("rel=\"modulepreload\"").count(), 2, "{head}");
    assert!(head.find("href=\"/assets/fill.1.js\"").unwrap() > map, "{head}");
    assert!(head.find("href=\"/assets/room.1.js\"").unwrap() > map, "{head}");
    assert!(!head.contains("visible.1.js"), "{head}");
    assert!(!head.contains("menu.1.js"), "{head}");
    assert!(!head.contains("bar.1.js"), "{head}");
  }

  #[tokio::test]
  async fn markdown_defaults_to_private_while_markdown_shared_is_public() {
    let s = surface();
    let app = s.around(
      Router::new()
        .route("/own", get(async |ask: Ask| ask.markdown("# Own".into())))
        .route("/pub", get(async |ask: Ask| ask.markdown_shared("# Pub".into()))),
    );
    let own = app.clone().oneshot(Request::builder().uri("/own?_format=md").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(own.headers().get(header::CACHE_CONTROL).unwrap(), OWN);
    assert_eq!(own.headers().get(header::VARY).unwrap(), "accept, cookie");

    let shared = app.oneshot(Request::builder().uri("/pub?_format=md").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(shared.headers().get(header::CACHE_CONTROL).unwrap(), SHARED);
    assert_eq!(shared.headers().get(header::VARY).unwrap(), "accept");
  }
}
