use crate::{
    http::{Ask, print},
    reads::clock,
    show::Receipt,
    stream::{QUIET, STILL_HERE, Speaker, ends, event, hello, stream},
};
use axum::{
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
    closing: bool,
    over: bool,
}
impl Drop for Live {
    fn drop(&mut self) {
        self.ask.surface.counts().watching.fetch_sub(1, Relaxed);
    }
}

pub(crate) async fn live(ask: Ask) -> Response {
    let (at, holds) = (ask.query("of").into_owned(), ask.query("holds").into_owned());
    if !at.starts_with('/') || at.starts_with("//") || holds.len() > 16 * 1024 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let holds: Vec<_> = holds.split(',').take(64).filter_map(|h| h.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    ask.surface.counts().watching.fetch_add(1, Relaxed);
    let live = Live {
        news: ask.surface.reads().changes.watch(),
        until: ends(&ask),
        hello: true,
        closing: false,
        over: false,
        at,
        holds,
        ask: ask.clone(),
    };
    stream(&ask, live)
}

enum Drew {
    Html(String),
    Same,
    Over,
    StaleBuild,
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
            return Drew::StaleBuild;
        }
        let holds = self.holds.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join(",");
        let mut h = (*ask.headers).clone();
        match holds.parse() {
            Ok(v) => {
                h.insert("surface-holds", v);
            }
            Err(_) => return Drew::Over,
        }
        ask.headers = Arc::new(h);
        ask.only = Some(Arc::new(stale.clone()));
        let sent = ask.sent.clone();
        let surface = self.ask.surface.clone();
        let (status, b) = match surface.visit_patch(ask).await {
            Ok((status, _, body)) if status == StatusCode::OK || status == StatusCode::NOT_FOUND => (status, body),
            Ok((status, _, _)) | Err(status) if status.is_server_error() => return Drew::Failed,
            Ok(_) | Err(_) => return Drew::Over,
        };
        self.closing = status == StatusCode::NOT_FOUND;
        let mut same = !self.closing;
        let returned = std::mem::take(&mut *sent.lock().unwrap());
        let returned_ids: HashSet<String> = returned.iter().map(|(id, _)| id.clone()).collect();
        self.holds.retain(|(id, _)| !stale.contains(id) || returned_ids.contains(id));
        for (id, is) in returned {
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
        if same || b.is_empty() { Drew::Same } else { Drew::Html(b) }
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
        if self.closing {
            self.over = true;
            return Some("event: over\ndata:\n\n".into());
        }
        if std::mem::take(&mut self.hello) {
            return Some(hello(&self.ask));
        }
        let quiet = Instant::now() + QUIET;
        let mut soonest = Instant::now();
        loop {
            let mut failed = false;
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
                    Drew::StaleBuild => {
                        self.over = true;
                        return None;
                    }
                    Drew::Same => {}
                    Drew::Failed => {
                        soonest += Duration::from_secs(2);
                        failed = true
                    }
                }
            }
            let due = if failed { Some(soonest) } else { self.due() }.map_or(quiet, |d| d.max(soonest)).min(quiet).min(self.until);
            tokio::select! {
                _ = sleep_until(due) => { let now = Instant::now(); if now >= self.until { return None }; if now >= quiet { return Some(STILL_HERE.into()) } }
                r = self.news.changed() => r.ok()?,
                _ = self.ask.surface.stopped() => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Changes, Document, Settings, http::tests::surface_with};
    use axum::{Router, body::Body, extract::Request, routing::get};
    use futures_util::{StreamExt, future::join_all};
    use std::{
        convert::Infallible,
        sync::atomic::{AtomicBool, AtomicU32},
    };
    use surface_view::View;
    use tower::ServiceExt;

    #[derive(Default)]
    struct Goods {
        drawn: AtomicU32,
        fails: AtomicBool,
        personal: AtomicBool,
    }
    fn goods() -> (crate::Surface, Arc<Goods>, Router) {
        let (s, g) = (surface_with(Settings::new(".").changes(Changes::alone())), Arc::new(Goods::default()));
        let had = g.clone();
        let page = async move |ask: Ask| -> Response {
            if had.fails.swap(false, Relaxed) {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            let (ask, had) = (&ask, &had);
            let part = async || {
                let read = ask.read("goods").told("goods");
                let read = if had.personal.load(Relaxed) { read } else { read.shared() };
                read.get(|| async { Ok::<_, Infallible>(()) }).await?;
                let n = had.drawn.fetch_add(1, Relaxed);
                tokio::time::sleep(Duration::from_millis(20)).await;
                Ok(View::kept(&format!("<p id=\"goods\">{n}</p>")))
            };
            ask.show::<Infallible>(Document::titled("Goods")).part_of("goods", (), part).shared().live().send().await.unwrap()
        };
        let app = s.around(Router::new().route("/goods", get(page)));
        (s, g, app)
    }
    async fn body(app: &Router, at: &str) -> Body {
        app.clone().oneshot(Request::builder().uri(at).body(Body::empty()).unwrap()).await.unwrap().into_body()
    }
    async fn follow(app: &Router) -> impl StreamExt<Item = String> + Unpin {
        let page = axum::body::to_bytes(body(app, "/goods?_format=patch").await, 1 << 20).await.unwrap();
        let page = String::from_utf8(page.to_vec()).unwrap();
        let is = page.split_once("data-is=\"").unwrap().1.split_once('"').unwrap().0;
        let q = form_urlencoded::Serializer::new(String::new())
            .append_pair("of", "/goods")
            .append_pair("holds", &format!("goods={is}"))
            .finish();
        let mut said = body(app, &format!("{AT}?{q}")).await.into_data_stream().map(|b| String::from_utf8(b.unwrap().to_vec()).unwrap());
        said.next().await;
        said
    }

    #[tokio::test(start_paused = true)]
    async fn a_shared_part_is_drawn_once_for_everyone_watching_it() {
        let (s, g, app) = goods();
        let mut watching = join_all((0..50).map(|_| follow(&app))).await;
        let before = g.drawn.load(Relaxed);
        s.changed(["goods"]).await;
        let told = join_all(watching.iter_mut().map(|w| w.next())).await;
        assert!(told.iter().all(|t| t.as_ref().unwrap().contains(&format!(">{before}</p>"))), "{told:?}");
        assert_eq!(g.drawn.load(Relaxed) - before, 1);
    }
    #[tokio::test(start_paused = true)]
    async fn a_part_wrongly_marked_shared_does_not_make_people_queue() {
        let (_, g, app) = goods();
        g.personal.store(true, Relaxed);
        let began = Instant::now();
        join_all((0..50).map(|_| body(&app, "/goods?_format=patch"))).await;
        assert_eq!(g.drawn.load(Relaxed), 50);
        assert!(began.elapsed() < Duration::from_millis(100), "{:?}", began.elapsed());
    }
    #[tokio::test(start_paused = true)]
    async fn a_page_that_could_not_be_drawn_is_tried_again_soon() {
        let (s, g, app) = goods();
        let mut page = follow(&app).await;
        g.fails.store(true, Relaxed);
        let began = Instant::now();
        s.changed(["goods"]).await;
        assert!(page.next().await.unwrap().contains("</p>"));
        assert!(began.elapsed() < Duration::from_secs(4), "{:?}", began.elapsed());
    }
}
