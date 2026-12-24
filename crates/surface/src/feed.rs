use crate::{
    http::{Ask, Patch},
    live::{Pack, event},
    reads::code,
};
use axum::{body::Body, response::Response};
use std::{
    collections::VecDeque,
    convert::Infallible,
    hash::{BuildHasher, RandomState},
    sync::{Arc, Mutex},
    time::Duration,
};
use surface_view::reader::Reader;
use tokio::{
    sync::broadcast::{
        self, Receiver,
        error::{RecvError, TryRecvError},
    },
    time::{Instant, sleep_until, timeout},
};

type Item<T> = (u64, Arc<T>);
type Since<T> = (Receiver<Item<T>>, u64, Option<Vec<Arc<T>>>);

pub struct Feed<T> {
    tell: broadcast::Sender<Item<T>>,
    past: Mutex<(u64, VecDeque<Item<T>>)>,
    born: String,
    keep: usize,
}

struct Watching<T, F> {
    heard: Receiver<Item<T>>,
    missed: Vec<Arc<T>>,
    at: u64,
    lost: bool,
    hello: bool,
    idle: bool,
    until: Instant,
    feed: Arc<Feed<T>>,
    ask: Ask,
    draw: F,
    pack: Pack,
}

const QUIET: Duration = Duration::from_secs(20);
const LASTS: Duration = Duration::from_secs(600);

impl<T: Send + Sync + 'static> Feed<T> {
    pub fn new(keep: usize) -> Arc<Feed<T>> {
        Arc::new(Feed {
            tell: broadcast::channel(keep).0,
            past: Mutex::new((0, VecDeque::new())),
            born: code(RandomState::new().hash_one(0)),
            keep,
        })
    }

    /// Where the feed is. Read this before the data a page is drawn from, so nothing falls between the two.
    pub fn at(&self) -> String {
        self.name(self.past.lock().unwrap().0)
    }
    fn name(&self, n: u64) -> String {
        format!("{}-{n}", self.born)
    }
    pub fn watching(&self) -> usize {
        self.tell.receiver_count()
    }

    pub fn send(&self, what: T) {
        let mut past = self.past.lock().unwrap();
        past.0 += 1;
        let item = (past.0, Arc::new(what));
        past.1.push_back(item.clone());
        if past.1.len() > self.keep {
            past.1.pop_front();
        }
        let _ = self.tell.send(item);
    }

    fn since(&self, from: &str) -> Since<T> {
        let past = self.past.lock().unwrap();
        let from = from
            .split_once('-')
            .filter(|(b, _)| *b == self.born)
            .and_then(|(_, n)| n.parse::<u64>().ok())
            .filter(|n| *n <= past.0 && past.0 - n <= past.1.len() as u64);
        (self.tell.subscribe(), past.0, from.map(|n| past.1.iter().filter(|x| x.0 > n).map(|x| x.1.clone()).collect()))
    }

    pub fn stream(self: &Arc<Self>, ask: Ask, draw: impl for<'a> Fn(&'a Ask, &T) -> Option<Patch<'a>> + Send + 'static) -> Response {
        let from = ask.headers.get("last-event-id").and_then(|h| h.to_str().ok()).unwrap_or(ask.query("at")).to_string();
        let (heard, at, missed) = self.since(&from);
        let spread = Duration::from_millis(ask.reader.now.0.unsigned_abs() % 60 * 1000);
        let pack = Pack::new(&ask);
        let w = Watching {
            heard,
            lost: missed.is_none(),
            missed: missed.unwrap_or_default(),
            at,
            hello: true,
            idle: false,
            until: Instant::now() + LASTS + spread,
            feed: self.clone(),
            ask,
            draw,
            pack,
        };
        let answer = Pack::new(&w.ask);
        answer.answer(Body::from_stream(futures_util::stream::unfold(w, |mut w| async move {
            let said = w.next().await?;
            let b = w.pack.pack(said);
            if w.idle {
                w.pack.rest()
            }
            Some((Ok::<_, Infallible>(b), w))
        })))
    }
}

impl<T: Send + Sync + 'static, F: for<'a> Fn(&'a Ask, &T) -> Option<Patch<'a>>> Watching<T, F> {
    async fn next(&mut self) -> Option<String> {
        if std::mem::take(&mut self.hello) {
            let hello = format!("retry: 1000\nevent: build\ndata: {}\n\n", self.ask.build());
            let missed = std::mem::take(&mut self.missed);
            return Some(hello + &self.told(&missed));
        }
        self.idle = false;
        loop {
            let next = tokio::select! { x = timeout(QUIET, self.heard.recv()) => x, _ = sleep_until(self.until) => return None, _ = self.ask.surface.stopped() => return None };
            let mut got = match next {
                Err(_) => {
                    self.idle = true;
                    return Some(":\n\n".into());
                }
                Ok(Err(RecvError::Closed)) => return None,
                Ok(Err(RecvError::Lagged(_))) => {
                    self.lost = true;
                    vec![]
                }
                Ok(Ok((n, x))) => {
                    self.at = n;
                    vec![x]
                }
            };
            while got.len() < 256 {
                match self.heard.try_recv() {
                    Ok((n, x)) => {
                        self.at = n;
                        got.push(x)
                    }
                    Err(TryRecvError::Lagged(_)) => self.lost = true,
                    Err(_) => break,
                }
            }
            let said = self.told(&got);
            if !said.is_empty() {
                return Some(said);
            }
        }
    }
    fn told(&mut self, got: &[Arc<T>]) -> String {
        self.ask.reader.now = Reader::now();
        let id = self.feed.name(self.at);
        if std::mem::take(&mut self.lost) {
            return format!("id: {id}\nevent: again\ndata:\n\n");
        }
        let html: String = got.iter().filter_map(|x| (self.draw)(&self.ask, x)).map(Patch::html).collect();
        if html.is_empty() {
            return String::new();
        }
        format!("id: {id}\n{}", event(&html))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gets_what_it_missed_or_is_told_to_ask_again() {
        let feed = Feed::new(3);
        let start = feed.at();
        let missed = |from: &str| feed.since(from).2.map(|l| l.iter().map(|x| **x).collect::<Vec<u32>>());
        assert_eq!(missed(&start), Some(vec![]));
        (1..=3).for_each(|n| feed.send(n));
        assert_eq!(missed(&start), Some(vec![1, 2, 3]));
        assert_eq!(missed(&feed.at()), Some(vec![]));
        feed.send(4);
        assert_eq!(missed(&start), None, "the first is forgotten");
        assert_eq!(missed("1-2"), None, "another server's place means nothing here");
        assert_eq!(missed(""), None);
    }
}
