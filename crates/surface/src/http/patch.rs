use super::{Ask, BUILD, Format, OWN, SHARED, escape, guard::host, vary};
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
}
impl Ask {
    pub fn answer(&self) -> Patch<'_> {
        Patch { ask: self, kind: "", body: String::new(), short: None, status: StatusCode::OK, plain: true, shared: false }
    }
}
impl Patch<'_> {
    fn write(&mut self, part: &str) {
        self.body += part;
        if let Some(s) = &mut self.short {
            *s += part
        }
    }
    fn add(mut self, kind: &str, value: &str, body: &str) -> Self {
        self.write(&format!("<template data-{kind}=\"{}\">{body}</template>", escape(value)));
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
        let open = format!(
            "<template data-region=\"{}\" data-is=\"{is}\"{}",
            escape(id),
            if inside.is_empty() { String::new() } else { format!(" data-holds=\"{inside}\"") }
        );
        let whole = format!("{open}>{}</template>", v.html);
        if let (Some(s), Some(had)) = (short, had) {
            self.short.get_or_insert_with(|| self.body.clone()).push_str(&format!("{open} data-was=\"{had}\">{s}</template>"))
        } else if let Some(s) = &mut self.short {
            *s += &whole
        }
        self.body += &whole;
        self
    }
    pub fn insert(mut self, list: &str, at: At<'_>, html: &View) -> Self {
        self.place(list, at, "", &html.to_string());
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
        let at = format!("{}{}", self.ask.surface.0.at, live::AT);
        self.write(&format!("<template data-follow=\"{at}\"></template>"));
        self
    }
    pub(crate) fn of(mut self, kind: &'static str) -> Self {
        self.kind = kind;
        self
    }
    pub(crate) fn partly(mut self) -> Self {
        self.short.get_or_insert_with(|| self.body.clone());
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
        let moved = if id.is_empty() { String::new() } else { format!(" data-move=\"{}\"", escape(id)) };
        self.write(&format!("<template data-into=\"{}\" data-at=\"{}\"{moved}>{body}</template>", escape(list), escape(at)));
    }
    pub fn toast(mut self, words: &str) -> Self {
        self.plain = false;
        self.add("toast", "", &escape(words))
    }
    pub fn redirect(mut self, path: &str) -> Self {
        self.plain = false;
        self.add("location", path, "")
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
        let id = self.ask.build().to_string();
        let head = [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            (
                header::CACHE_CONTROL,
                if self.shared {
                    SHARED
                } else if self.short.is_some() {
                    "no-store"
                } else {
                    OWN
                }
                .into(),
            ),
            (header::VARY, vary(self.shared).into()),
            (BUILD, id.clone()),
        ];
        if !self.ask.get || !self.plain || self.status != StatusCode::OK {
            return (self.status, head, self.short.unwrap_or(self.body)).into_response();
        }
        let tag = format!("\"{}\"", surface_view::digest(self.body.as_bytes()));
        let etag = format!("W/{tag}");
        let matches = self
            .ask
            .headers
            .get_all(header::IF_NONE_MATCH)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .any(|v| v == "*" || v.strip_prefix("W/").unwrap_or(v) == tag);
        if matches {
            return (
                StatusCode::NOT_MODIFIED,
                [
                    (header::ETAG, etag),
                    (header::CACHE_CONTROL, if self.shared { SHARED } else { OWN }.into()),
                    (header::VARY, vary(self.shared).into()),
                    (BUILD, id),
                ],
            )
                .into_response();
        }
        (self.status, head, [(header::ETAG, etag)], self.short.unwrap_or(self.body)).into_response()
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
