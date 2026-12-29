use super::{
  Ask, BUILD, Format, OWN, SHARED, escape,
  guard::{host, local_path},
  vary,
};
use crate::{held::Drawn, live};
use axum::{
  http::{HeaderName, HeaderValue, StatusCode, header},
  response::{IntoResponse, Redirect, Response},
};
use surface_view::View;

const KIND: HeaderName = HeaderName::from_static("surface-kind");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At<'a> {
  Start,
  End,
  Before(&'a str),
}

pub struct Patch<'a> {
  ask: &'a Ask,
  kind: &'static str,
  body: String,
  short: Option<String>,
  status: StatusCode,
  plain: bool,
  shared: bool,
  no_store: bool,
}
impl Ask {
  pub fn answer(&self) -> Patch<'_> {
    Patch { ask: self, kind: "", body: String::new(), short: None, status: StatusCode::OK, plain: true, shared: false, no_store: false }
  }
}

fn write_template(out: &mut String, kind: &str, value: &str, body: &str) {
  out.reserve(32 + kind.len() + value.len() + body.len());
  out.push_str("<template data-");
  out.push_str(kind);
  out.push_str("=\"");
  out.push_str(value);
  out.push_str("\">");
  out.push_str(body);
  out.push_str("</template>");
}

fn write_region(out: &mut String, id: &str, is: &str, inside: &str, was: Option<&str>, html: &str) {
  out.reserve(48 + id.len() + is.len() + inside.len() + was.map_or(0, |w| w.len() + 12) + html.len());
  out.push_str("<template data-region=\"");
  out.push_str(id);
  out.push_str("\" data-is=\"");
  out.push_str(is);
  out.push('"');
  if !inside.is_empty() {
    out.push_str(" data-holds=\"");
    out.push_str(inside);
    out.push('"');
  }
  if let Some(was) = was {
    out.push_str(" data-was=\"");
    out.push_str(was);
    out.push('"');
  }
  out.push('>');
  out.push_str(html);
  out.push_str("</template>");
}

fn write_place(out: &mut String, list: &str, at: &str, id: &str, body: &str) {
  out.reserve(48 + list.len() + at.len() + id.len() + body.len());
  out.push_str("<template data-into=\"");
  out.push_str(list);
  out.push_str("\" data-at=\"");
  out.push_str(at);
  out.push('"');
  if !id.is_empty() {
    out.push_str(" data-move=\"");
    out.push_str(id);
    out.push('"');
  }
  out.push('>');
  out.push_str(body);
  out.push_str("</template>");
}

impl Patch<'_> {
  fn add(mut self, kind: &str, value: &str, body: &str) -> Self {
    let value = escape(value);
    write_template(&mut self.body, kind, &value, body);
    if let Some(s) = &mut self.short {
      write_template(s, kind, &value, body);
    }
    self
  }
  pub fn title(self, t: &str) -> Self {
    self.add("title", "", &escape(t))
  }
  pub fn region(self, id: &str, html: &View) -> Self {
    if let Some(shown) = &self.ask.surface.0.shown {
      shown.compare(self.ask.came_from().as_ref().map_or("", |u| u.path()), id, html.as_str(), self.ask.address())
    }
    self.part(id, &Drawn::new(html.as_str()), "")
  }
  pub(super) fn drawn(self, (id, html): &(&str, View)) -> Self {
    self.part(id, &Drawn::new(html.as_str()), "")
  }
  pub(crate) fn part(mut self, id: &str, v: &Drawn<'_>, inside: &str) -> Self {
    let had = self.ask.holds(id);
    let Some((is, short)) = (!self.shared).then(|| self.ask.fingerprint(id, v, had)).flatten() else {
      return self.add("region", id, &v.html);
    };
    let escaped_id = escape(id);
    if let (Some(s), Some(had)) = (short, had) {
      let was = escape(print(had));
      let out = self.short.get_or_insert_with(|| self.body.clone());
      write_region(out, &escaped_id, &is, inside, Some(&was), &s);
      if self.ask.get {
        write_region(&mut self.body, &escaped_id, &is, inside, None, &v.html);
      }
    } else {
      if let Some(out) = &mut self.short {
        write_region(out, &escaped_id, &is, inside, None, &v.html);
      }
      write_region(&mut self.body, &escaped_id, &is, inside, None, &v.html);
    }
    self
  }
  pub fn insert(mut self, list: &str, at: At<'_>, html: &View) -> Self {
    self.place(list, at, "", html.as_str());
    self
  }
  pub fn text(self, id: &str, words: &str) -> Self {
    self.add("words", id, &escape(words))
  }
  pub fn move_item(mut self, id: &str, list: &str, at: At<'_>) -> Self {
    self.place(list, at, id, "");
    self
  }
  pub fn remove(self, id: &str) -> Self {
    self.add("gone", id, "")
  }
  pub fn by(self, key: &str) -> Self {
    if key.is_empty() { self } else { self.add("by", key, "") }
  }
  pub(crate) fn html(self) -> String {
    self.body
  }
  pub(crate) fn shared(mut self, shared: bool) -> Self {
    self.shared = shared;
    self
  }
  pub(crate) fn follows(mut self) -> Self {
    let write = |out: &mut String| {
      out.push_str("<template data-follow=\"");
      out.push_str(&self.ask.surface.0.at);
      out.push_str(live::AT);
      out.push_str("\"></template>");
    };
    write(&mut self.body);
    if let Some(s) = &mut self.short {
      write(s);
    }
    self
  }
  pub(crate) fn of(mut self, kind: &'static str) -> Self {
    self.kind = kind;
    self
  }
  pub(crate) fn partly(mut self) -> Self {
    self.no_store = true;
    self
  }
  pub async fn refresh_or(mut self, otherwise: &str) -> Response {
    let ask = self.ask;
    if !ask.patch {
      return Redirect::to(otherwise).into_response();
    }
    let target_auth = host(&ask.headers);
    let from = ask
      .came_from()
      .filter(|u| {
        u.authority().is_some_and(|a| {
          a.as_str().eq_ignore_ascii_case(target_auth)
            || (a.port().is_none() && target_auth.split_once(':').is_none() && a.host().eq_ignore_ascii_case(target_auth))
        })
      })
      .map(|u| Format::split(&u).1.to_string());
    let Ok((StatusCode::OK, kind, body)) = ask.surface.visit_patch(ask.elsewhere(from.as_deref().unwrap_or(otherwise))).await else {
      return self.redirect(otherwise).send();
    };
    self.body.insert_str(0, &body);
    self.short = None;
    self.no_store = false;
    let mut resp = self.send();
    if let Some(k) = kind
      && let Ok(v) = HeaderValue::from_str(&k)
    {
      resp.headers_mut().entry(KIND).or_insert(v);
    }
    resp
  }
  fn place(&mut self, list: &str, at: At<'_>, id: &str, body: &str) {
    let at = match at {
      At::Start => "start",
      At::End => "end",
      At::Before(id) => id,
    };
    let list = escape(list);
    let at = escape(at);
    let id = escape(id);
    write_place(&mut self.body, &list, &at, &id, body);
    if let Some(s) = &mut self.short {
      write_place(s, &list, &at, &id, body);
    }
  }
  pub fn toast(mut self, words: &str) -> Self {
    self.plain = false;
    self.add("toast", "", &escape(words))
  }
  pub fn redirect(mut self, path: &str) -> Self {
    self.plain = false;
    if local_path(path) || ((path.starts_with("https://") || path.starts_with("http://")) && !path.bytes().any(|b| b.is_ascii_control())) {
      self.add("location", path, "")
    } else {
      self
    }
  }
  pub fn open(mut self, id: &str) -> Self {
    self.plain = false;
    self.add("open", id, "")
  }
  pub fn refused(mut self) -> Self {
    self.status = StatusCode::UNPROCESSABLE_ENTITY;
    self
  }
  pub fn signed_out(mut self) -> Self {
    self.status = StatusCode::UNAUTHORIZED;
    self
  }
  pub fn send(self) -> Response {
    let kind = self.kind;
    let mut r = self.sent();
    if !kind.is_empty() {
      r.headers_mut().insert(KIND, HeaderValue::from_static(kind));
    }
    r
  }
  fn sent(self) -> Response {
    let build = self.ask.now.build_header.clone();
    let cache = if self.shared && !self.no_store {
      SHARED
    } else if self.no_store || self.short.is_some() {
      "no-store"
    } else {
      OWN
    };
    let head = [
      (header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
      (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
      (header::VARY, HeaderValue::from_static(vary(self.shared))),
      (header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'")),
      (BUILD, build.clone()),
    ];
    if !self.ask.get || !self.plain || self.status != StatusCode::OK || self.no_store {
      return (self.status, head, self.short.unwrap_or(self.body)).into_response();
    }
    let digest = surface_view::digest(self.body.as_bytes());
    let mut etag = String::with_capacity(digest.len() + 4);
    etag.push_str("W/\"");
    etag.push_str(&digest);
    etag.push('"');
    let tag = &etag[2..];
    let matches = self
      .ask
      .headers
      .get_all(header::IF_NONE_MATCH)
      .iter()
      .filter_map(|v| v.to_str().ok())
      .flat_map(|v| v.split(','))
      .map(str::trim)
      .any(|v| v == "*" || v.strip_prefix("W/").unwrap_or(v) == tag);
    let etag_val = HeaderValue::from_str(&etag).unwrap();
    if matches {
      return (
        StatusCode::NOT_MODIFIED,
        [
          (header::ETAG, etag_val),
          (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
          (header::VARY, HeaderValue::from_static(vary(self.shared))),
          (BUILD, build),
        ],
      )
        .into_response();
    }
    (self.status, head, [(header::ETAG, etag_val)], self.short.unwrap_or(self.body)).into_response()
  }
}

impl IntoResponse for Patch<'_> {
  fn into_response(self) -> Response {
    self.send()
  }
}

pub(crate) fn print(held: &str) -> &str {
  held.split('~').next().unwrap_or("")
}

#[cfg(test)]
mod tests {
  use super::super::tests::surface;
  use super::*;
  use axum::{Router, body::Body, extract::Request, http::HeaderMap, routing::get};
  use tower::ServiceExt;

  async fn patch_body(app: &Router, uri: &str, heads: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
    let req = heads.iter().fold(Request::builder().uri(uri), |r, (k, v)| r.header(*k, *v)).body(Body::empty()).unwrap();
    let (parts, body) = app.clone().oneshot(req).await.unwrap().into_parts();
    (parts.status, parts.headers, String::from_utf8(axum::body::to_bytes(body, 1 << 20).await.unwrap().to_vec()).unwrap())
  }

  #[tokio::test]
  async fn data_was_emits_only_the_validated_fingerprint_hex() {
    let s = surface();
    let long = format!("<main id=\"main\"><p data-key=\"a\">{}</p><p data-key=\"b\">{}</p></main>", "x".repeat(700), "y".repeat(700));
    let next = format!("<main id=\"main\"><p data-key=\"a\">{}</p><p data-key=\"b\">{}</p></main>", "x".repeat(700), "z".repeat(700));
    let app = s.around(
      Router::new()
        .route("/first", get(move |ask: Ask| async move { ask.answer().region("main", &View::kept(&long)).send() }))
        .route("/next", get(move |ask: Ask| async move { ask.answer().region("main", &View::kept(&next)).send() })),
    );
    let (_, h1, b1) = patch_body(&app, "/first?_format=patch", &[]).await;
    assert_eq!(h1.get(header::CONTENT_SECURITY_POLICY).unwrap(), "default-src 'none'; frame-ancestors 'none'");
    let is = b1.split("data-is=\"").nth(1).unwrap().split('"').next().unwrap();
    let forged = format!("main={is}~\" onload=\"alert(1)");
    let (_, h2, b2) = patch_body(&app, "/next?_format=patch", &[("surface-holds", &forged)]).await;
    assert!(b2.contains(&format!("data-was=\"{is}\"")), "{b2}");
    assert!(!b2.contains("onload"), "{b2}");
    assert_eq!(h2.get(header::CACHE_CONTROL).unwrap(), "no-store");
    let etag = h2.get(header::ETAG).unwrap().to_str().unwrap();
    let (st3, _, _) = patch_body(&app, "/next?_format=patch", &[("surface-holds", &forged), ("if-none-match", etag)]).await;
    assert_eq!(st3, StatusCode::NOT_MODIFIED);
  }

  #[tokio::test]
  async fn partial_patches_skip_etag_while_full_patches_return_304() {
    let s = surface();
    let app = s.around(
      Router::new()
        .route("/full", get(async |ask: Ask| ask.answer().title("Same").send()))
        .route("/part", get(async |ask: Ask| ask.answer().title("Same").partly().send())),
    );
    let (st, h, _) = patch_body(&app, "/full?_format=patch", &[]).await;
    assert_eq!(st, StatusCode::OK);
    let etag = h.get(header::ETAG).unwrap().to_str().unwrap();
    let (st304, _, _) = patch_body(&app, "/full?_format=patch", &[("if-none-match", etag)]).await;
    assert_eq!(st304, StatusCode::NOT_MODIFIED);

    let (stp, hp, _) = patch_body(&app, "/part?_format=patch", &[]).await;
    assert_eq!(stp, StatusCode::OK);
    assert_eq!(hp.get(header::CACHE_CONTROL).unwrap(), "no-store");
    assert!(hp.get(header::ETAG).is_none());
  }

  #[tokio::test]
  async fn redirect_allows_only_local_and_http_urls() {
    let s = surface();
    let app = s.around(Router::new().route(
      "/go",
      get(async |ask: Ask| {
        let to = ask.query("to").into_owned();
        ask.answer().redirect(&to).send()
      }),
    ));
    for good in ["/next", "https://example.test/ok", "http://example.test/ok"] {
      let (_, _, b) = patch_body(&app, &format!("/go?_format=patch&to={}", urlencoding(good)), &[]).await;
      assert!(b.contains("data-location="), "{good}: {b}");
    }
    for bad in ["javascript:alert(1)", "data:text/html,hi", "//evil.test", "/\\evil.test", "https://evil.test/\n"] {
      let (_, _, b) = patch_body(&app, &format!("/go?_format=patch&to={}", urlencoding(bad)), &[]).await;
      assert!(!b.contains("data-location="), "{bad}: {b}");
    }
  }

  fn urlencoding(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
  }
}
