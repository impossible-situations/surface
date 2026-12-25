use super::{
    Ask, Surface,
    ask::{REMEMBERED, mine_in, settled},
    format::{FORMAT, Format},
    said,
};
use axum::{
    extract::{Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use std::sync::atomic::Ordering;

pub(super) fn host(h: &HeaderMap) -> &str {
    said(h, header::HOST)
}
impl Surface {
    pub(super) fn public(&self, h: &HeaderMap) -> bool {
        self.0.hosts.iter().any(|n| n == host(h))
    }
    pub(super) fn origin(&self, h: &HeaderMap) -> String {
        let at = host(h);
        if self.public(h) {
            return format!("https://{at}");
        }
        let (name, port) = at.split_once(':').map_or((at, None), |(n, p)| (n, Some(p)));
        let valid_port = port.is_none_or(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        if matches!(name, "127.0.0.1" | "localhost") && valid_port { format!("http://{at}") } else { "http://127.0.0.1".into() }
    }
}
const EVERY: [(HeaderName, HeaderValue); 5] = [
    (header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
    (header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin")),
    (HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin")),
    (HeaderName::from_static("cross-origin-resource-policy"), HeaderValue::from_static("same-origin")),
    (HeaderName::from_static("permissions-policy"), HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()")),
];

pub(super) fn safe(m: &Method) -> bool {
    matches!(*m, Method::GET | Method::HEAD)
}

pub(super) fn local_path(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("//") && !path.starts_with("/\\")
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
        a.headers_mut().entry(header::STRICT_TRANSPORT_SECURITY).or_insert(HeaderValue::from_static("max-age=63072000"));
    }
    a
}

pub(super) async fn guard(State(s): State<Surface>, mut r: Request, next: Next) -> Response {
    let strict = s.0.news.is_none() && s.public(r.headers());
    let safe = safe(r.method());
    if !safe && said(r.headers(), "sec-fetch-site") != "same-origin" {
        return finish(StatusCode::FORBIDDEN.into_response(), strict);
    }
    let (format, uri) = Format::split(r.uri());
    if format == Format::Patch && safe && said(r.headers(), "sec-fetch-dest") == "document" {
        let to = uri.to_string();
        return finish(if local_path(&to) { Redirect::to(&to).into_response() } else { StatusCode::BAD_REQUEST.into_response() }, strict);
    }
    *r.uri_mut() = uri;
    let ask = Ask::new(s, &r, format);
    r.extensions_mut().insert(ask.clone());
    let mut a = settled(next.run(r).await, &ask);
    if ask.wrote.load(Ordering::Relaxed)
        && let Some(m) = ask.mine()
        && let Ok(c) = HeaderValue::from_str(&format!(
            "{}={}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{}",
            mine_in(&ask.surface),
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
        && let Ok(v) = HeaderValue::from_str(&ask.own.tally.said())
    {
        a.headers_mut().append("server-timing", v);
    }
    finish(a, strict)
}

#[cfg(test)]
mod tests {
    use super::super::tests::surface;
    use super::*;

    #[test]
    fn a_policy_names_only_hosts_the_app_knows() {
        let from = |h: &str| surface().origin(&HeaderMap::from_iter([(header::HOST, HeaderValue::from_str(h).unwrap())]));
        assert_eq!(
            [from("app.test"), from("localhost:4400"), from("127.0.0.1:80"), from("evil.test"), from("localhost:80;x")],
            ["https://app.test", "http://localhost:4400", "http://127.0.0.1:80", "http://127.0.0.1", "http://127.0.0.1"]
        );
    }
}
