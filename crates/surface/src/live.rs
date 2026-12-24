use crate::{
    http::{Ask, BUILD, print},
    reads::clock,
    show::Receipt,
    stream::{QUIET, STILL_HERE, Speaker, ends, event, hello, stream},
};
use axum::{
    body::to_bytes,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use std::{
    collections::HashSet,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, sleep_until},
};

pub(crate) const AT: &str = "/surface/live";
const GAP: Duration = Duration::from_millis(200);

struct Live {
    ask: Ask,
    at: String,
    holds: Vec<(String, String)>,
    news: watch::Receiver<u64>,
    until: Instant,
    hello: bool,
    over: bool,
}
impl Drop for Live {
    fn drop(&mut self) {
        self.ask.surface.counts().watching.fetch_sub(1, Relaxed);
    }
}

pub(crate) async fn live(ask: Ask) -> Response {
    let asked = |n: &str| {
        form_urlencoded::parse(ask.address().split_once('?').map_or("", |x| x.1).as_bytes())
            .find(|p| p.0 == n)
            .map_or(String::new(), |p| p.1.into_owned())
    };
    let (at, holds) = (asked("of"), asked("holds"));
    if !at.starts_with('/') || at.starts_with("//") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let holds = holds.split(',').filter_map(|h| h.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    ask.surface.counts().watching.fetch_add(1, Relaxed);
    let live = Live { news: ask.surface.reads().changes.watch(), until: ends(&ask), hello: true, over: false, at, holds, ask: ask.clone() };
    stream(&ask, live)
}

enum Drew {
    Html(String),
    Same,
    Over,
    Failed,
}
impl Live {
    fn receipts(&self) -> impl Iterator<Item = (&String, Receipt)> {
        let hears = self.ask.surface.reads().changes.hears();
        self.holds.iter().filter_map(|(id, h)| Some((id, Receipt::read(h)?))).filter(move |(_, r)| hears || !r.used.heard)
    }
    fn stale(&self) -> HashSet<String> {
        self.receipts().filter(|(_, r)| !r.stands(&self.ask)).map(|(id, _)| id.clone()).collect()
    }
    fn due(&self) -> Option<Instant> {
        self.receipts().filter_map(|(_, r)| r.used.until).min().map(|u| Instant::now() + Duration::from_millis(u.saturating_sub(clock())))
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
        if !shows || !r.headers().contains_key(BUILD) {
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
impl Speaker for Live {
    fn rests(&self) -> bool {
        true
    }
    async fn next(&mut self) -> Option<String> {
        if self.over {
            return None;
        }
        if std::mem::take(&mut self.hello) {
            return Some(hello(&self.ask));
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
                _ = sleep_until(due) => { let now = Instant::now(); if now >= self.until { return None }; if now >= quiet { return Some(STILL_HERE.into()) } }
                r = self.news.changed() => r.ok()?,
                _ = self.ask.surface.stopped() => return None,
            }
        }
    }
}
