use crate::{
    http::{Ask, print, streaming},
    reads::clock,
    show::Receipt,
};
use axum::{
    body::{Body, Bytes, to_bytes},
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use flate2::{Compression, write::DeflateEncoder};
use std::{
    collections::HashSet,
    convert::Infallible,
    io::Write,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, sleep_until},
};

pub(crate) const AT: &str = "/surface/live";
const QUIET: Duration = Duration::from_secs(20);
const LASTS: Duration = Duration::from_secs(600);
/// A page is redrawn no more often than this, however much changes.
const GAP: Duration = Duration::from_millis(200);

/// A gzip stream that can put its compressor down between messages, because each one takes hundreds of kilobytes.
#[derive(Default)]
pub(crate) struct Pack {
    on: bool,
    begun: bool,
    now: Option<DeflateEncoder<Vec<u8>>>,
}
impl Pack {
    pub(crate) fn new(ask: &Ask) -> Pack {
        Pack {
            on: ask.headers.get(header::ACCEPT_ENCODING).is_some_and(|e| e.to_str().unwrap_or("").contains("gzip")),
            ..Default::default()
        }
    }
    pub(crate) fn pack(&mut self, said: String) -> Bytes {
        if !self.on {
            return said.into();
        }
        let z = self.now.get_or_insert_with(|| DeflateEncoder::new(Vec::new(), Compression::fast()));
        if !std::mem::replace(&mut self.begun, true) {
            z.get_mut().extend([0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255])
        }
        z.write_all(said.as_bytes()).and_then(|_| z.flush()).expect("writing to memory");
        std::mem::take(z.get_mut()).into()
    }
    pub(crate) fn rest(&mut self) {
        self.now = None
    }
    pub(crate) fn answer(&self, body: Body) -> Response {
        let mut r = streaming(body);
        if self.on {
            r.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        }
        r
    }
}
pub(crate) fn event(html: &str) -> String {
    format!("data: {}\n\n", html.replace('\r', "").replace('\n', "\ndata: "))
}

struct Live {
    ask: Ask,
    at: String,
    holds: Vec<(String, String)>,
    news: watch::Receiver<u64>,
    until: Instant,
    hello: bool,
    over: bool,
    pack: Pack,
}
impl Drop for Live {
    fn drop(&mut self) {
        self.ask.surface.counts().watching.fetch_sub(1, Relaxed);
    }
}

/// Everything that changes on an open page, whoever changed it. The page is asked for again as its reader would ask, and only the parts that are no longer right are made.
pub(crate) async fn live(ask: Ask) -> Response {
    let asked = |n: &str| {
        form_urlencoded::parse(ask.address().split_once('?').map_or("", |x| x.1).as_bytes())
            .find(|p| p.0 == n)
            .map_or(String::new(), |p| p.1.into_owned())
    };
    let (at, holds) = (asked("of"), asked("holds"));
    if !at.starts_with('/') || at.starts_with("//") {
        return axum::response::IntoResponse::into_response(StatusCode::BAD_REQUEST);
    }
    let holds = holds.split(',').filter_map(|h| h.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    ask.surface.counts().watching.fetch_add(1, Relaxed);
    let spread = Duration::from_millis(ask.reader.now.0.unsigned_abs() % 60 * 1000);
    let l = Live {
        news: ask.surface.reads().changes.watch(),
        until: Instant::now() + LASTS + spread,
        hello: true,
        over: false,
        pack: Pack::new(&ask),
        at,
        holds,
        ask,
    };
    let answer = Pack { on: l.pack.on, ..Default::default() };
    answer.answer(Body::from_stream(futures_util::stream::unfold(l, |mut l| async move {
        let said = l.next().await?;
        let b = l.pack.pack(said);
        l.pack.rest();
        Some((Ok::<_, Infallible>(b), l))
    })))
}

enum Drew {
    Html(String),
    Same,
    Over,
    Failed,
}
impl Live {
    fn receipts(&self) -> impl Iterator<Item = (&String, Receipt)> {
        self.holds.iter().filter_map(|(id, h)| Some((id, Receipt::read(h)?)))
    }
    /// The parts that are no longer right. While changes are not being heard, only time says so.
    fn stale(&self) -> HashSet<String> {
        let hears = self.ask.surface.reads().changes.hears();
        self.receipts().filter(|(_, r)| (hears || r.used.until.is_some()) && !r.stands(&self.ask)).map(|(id, _)| id.clone()).collect()
    }
    fn due(&self) -> Option<Instant> {
        self.receipts().filter_map(|(_, r)| r.used.until).min().map(|u| Instant::now() + Duration::from_millis(u.saturating_sub(clock())))
    }

    async fn next(&mut self) -> Option<String> {
        if self.over {
            return None;
        }
        if std::mem::take(&mut self.hello) {
            return Some(format!("event: build\ndata: {}\n\n", self.ask.build()));
        }
        let quiet = Instant::now() + QUIET;
        let mut soonest = Instant::now();
        loop {
            self.news.borrow_and_update();
            let stale = self.stale();
            if !stale.is_empty() {
                sleep_until(soonest).await;
                soonest = Instant::now() + GAP;
                match self.draw(stale).await {
                    Drew::Html(h) => return Some(event(&h)),
                    Drew::Over => {
                        self.over = true;
                        return Some("event: over\ndata:\n\n".into());
                    }
                    Drew::Same => {}
                    Drew::Failed => soonest += Duration::from_secs(2),
                }
            }
            let due = self.due().map_or(quiet, |d| d.max(soonest)).min(quiet).min(self.until);
            tokio::select! {
                _ = sleep_until(due) => { let now = Instant::now(); if now >= self.until { return None }; if now >= quiet { return Some(":\n\n".into()) } }
                r = self.news.changed() => r.ok()?,
                _ = self.ask.surface.stopped() => return None,
            }
        }
    }

    async fn draw(&mut self, stale: HashSet<String>) -> Drew {
        let mut ask = self.ask.elsewhere(&self.at);
        if ask.build() != self.ask.build() {
            return Drew::Failed;
        }
        let holds = self.holds.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join(",");
        let mut h = (*ask.headers).clone();
        if let Ok(v) = holds.parse() {
            h.insert("surface-holds", v);
        }
        ask.headers = Arc::new(h);
        ask.only = Some(Arc::new(stale));
        let sent = ask.sent.clone();
        let surface = self.ask.surface.clone();
        let r = surface.visit(ask).await;
        if r.status().is_server_error() {
            return Drew::Failed;
        }
        let shows = r.status() == StatusCode::OK || r.status() == StatusCode::NOT_FOUND;
        if !shows || !r.headers().contains_key("surface-build") {
            return Drew::Over;
        }
        self.over = r.status() == StatusCode::NOT_FOUND;
        let Ok(b) = to_bytes(r.into_body(), usize::MAX).await else { return Drew::Failed };
        let mut same = !self.over;
        for (id, is) in std::mem::take(&mut *sent.lock().unwrap()) {
            match self.holds.iter_mut().find(|h| h.0 == id) {
                Some(h) => {
                    same &= print(&h.1) == print(&is);
                    h.1 = is
                }
                None => {
                    same = false;
                    self.holds.push((id, is))
                }
            }
        }
        if same || b.is_empty() { Drew::Same } else { Drew::Html(String::from_utf8_lossy(&b).into_owned()) }
    }
}
