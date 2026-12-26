use super::{Ask, Format, OWN, Patch, SHARED, escape, guard::local_path, loader, patch::print, said, vary};
use crate::{held::Drawn, live};
use axum::{
  http::{StatusCode, header},
  response::{IntoResponse, Redirect, Response},
};
use base64::Engine;
use sha2::Digest;
use std::{borrow::Cow, sync::Arc};
use surface_view::View;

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
    if d.live && !self.now.release.imports.contains_key("@surface/follow") {
      eprintln!("{} is live, and nothing in the browser follows it: add `follow` to the modules in surface.json", self.path)
    } else if d.live && held.iter().any(|h| h.contains('~')) {
      d.body +=
        &format!("<div data-island=\"@surface/follow\" data-load=\"idle\" data-at=\"{}{}\" hidden></div>", self.surface.0.at, live::AT)
    }
    d.body = regions.map(|r| &*r.1.html).collect::<String>() + &d.body;
    if let Some(shown) = &self.surface.0.shown {
      shown.remember(self.address(), &d.body)
    }
    self.document(d)
  }
  pub(crate) fn fingerprint(&self, id: &str, v: &Drawn<'_>, had: Option<&str>) -> Option<(String, Option<Arc<str>>)> {
    let receipt = self.receipts.lock().unwrap().get(id).cloned().unwrap_or_default();
    let sent = self.surface.0.held.send(v, had.map(print), !receipt.is_empty())?;
    let is = sent.is + &receipt;
    self.sent.lock().unwrap().push((id.into(), is.clone()));
    Some((is, sent.short))
  }
  pub(crate) fn peek_fingerprint(&self, id: &str, v: &Drawn<'_>) -> Option<String> {
    let receipt = self.receipts.lock().unwrap().get(id).cloned().unwrap_or_default();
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
    let (now, inner) = (&self.now, &self.surface.0);
    let file = |n: &str| format!("/assets/{}", now.release.files[n]);
    let mut attrs = format!(" lang=\"{}\" data-build=\"{}\"", escape(&inner.config.reader.language), now.release.id);
    let mut extra = String::new();
    if let Some(n) = &inner.news {
      attrs += &format!(" data-dev=\"{}\" data-from=\"{}\"", n.borrow().at, inner.at);
      extra = format!("<script type=\"module\" src=\"{}\"></script>", file("surface.dev.js"))
    }
    if !d.shared {
      for (name, value) in inner.config.remembers.attrs(&self.headers) {
        attrs += &format!(" data-{name}=\"{value}\"")
      }
    }
    let (first, first_hash) = inner
      .remembers
      .as_ref()
      .filter(|_| d.shared)
      .map_or_else(Default::default, |(script, hash)| (format!("<script>{script}</script>"), format!(" 'sha256-{hash}'")));
    for (k, v) in &d.attrs {
      attrs += &if v.is_empty() { format!(" {k}") } else { format!(" {k}=\"{}\"", escape(v)) }
    }
    let face = now
      .release
      .face
      .as_ref()
      .filter(|_| d.sheet.is_none())
      .and_then(|f| now.release.files.get(f))
      .map_or(String::new(), |f| format!("<link rel=\"preload\" href=\"/assets/{f}\" as=\"font\" type=\"font/woff2\" crossorigin>"));
    let kind = if now.maps.contains_key(d.kind) {
      d.kind
    } else {
      eprintln!("{} is of the kind `{}`, which surface.json does not list under `kinds`", self.path, d.kind);
      ""
    };
    let (map, map_hash) = &now.maps[kind];
    if !kind.is_empty() {
      attrs += &format!(" data-kind=\"{kind}\"")
    }
    let mut head: String = d
      .meta
      .iter()
      .filter(|m| !m.1.is_empty())
      .map(|(k, v)| format!("<meta {}=\"{k}\" content=\"{}\">", if k.starts_with("og:") { "property" } else { "name" }, escape(v)))
      .collect();
    if let Some(f) = now.release.files.get("favicon.svg") {
      head += &format!("<link rel=\"icon\" type=\"image/svg+xml\" href=\"/assets/{f}\">")
    }
    if !d.canonical.is_empty() {
      head += &format!("<link rel=\"canonical\" href=\"{}\">", escape(&d.canonical))
    }
    if let Some(a) = &d.about {
      head += &format!("<script type=\"application/ld+json\">{}</script>", a.to_string().replace('<', "\\u003c"))
    }
    head += &d.head;
    let frame = inner.frame.as_ref().filter(|_| !d.allow_embedding).map(|f| f(self)).unwrap_or_default();
    head += &frame.head;
    let html = format!(
      "<!doctype html><html{attrs}><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{}</title>{first}{face}<link rel=\"stylesheet\" href=\"{}\"{}>{}<script type=\"importmap\">{}</script>{extra}<script type=\"module\" src=\"{}\"></script></head><body>{}{}</body></html>",
      escape(&d.title),
      d.sheet.as_deref().map_or_else(|| Cow::Owned(file("app.css")), escape),
      if d.sheet.is_none() { " data-sheet" } else { "" },
      head,
      map,
      file(&format!("{}.js", loader(kind))),
      d.body,
      frame.body
    );
    let same = inner.news.is_some() || d.allow_embedding;
    (
      [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CACHE_CONTROL, if d.shared && inner.news.is_none() { SHARED } else { OWN }),
        (header::VARY, vary(d.shared)),
        (header::X_FRAME_OPTIONS, if same { "SAMEORIGIN" } else { "DENY" }),
        (
          header::CONTENT_SECURITY_POLICY,
          &policy(
            &self.surface.origin(&self.headers),
            map_hash,
            &first_hash,
            &inner.config.styles,
            &inner.leads,
            if same { "'self'" } else { "'none'" },
            d.allow_frames,
          ),
        ),
      ],
      html,
    )
      .into_response()
  }
}

pub(crate) fn seal(script: &str) -> String {
  base64::prelude::BASE64_STANDARD.encode(sha2::Sha256::digest(script.as_bytes()))
}
fn policy(at: &str, map: &str, first: &str, styles: &[String], leads: &[String], framed: &str, frames: bool) -> String {
  let frames = if frames { "frame-src 'self'; " } else { "" };
  let styles: String = styles.iter().map(|s| format!(" {at}{s}")).collect();
  let leads: String = leads.iter().map(|s| format!(" {s}")).collect();
  format!(
    "default-src 'none'; script-src {at}/assets/ 'sha256-{map}'{first}; style-src {at}/assets/{styles}; connect-src 'self'; img-src 'self'; font-src {at}/assets/; form-action 'self'{leads}; base-uri 'none'; {frames}frame-ancestors {framed}; require-trusted-types-for 'script'; trusted-types surface"
  )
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
