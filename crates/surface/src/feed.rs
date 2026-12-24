use crate::{
    http::{Ask, Patch, said},
    reads::code,
    stream::{QUIET, STILL_HERE, Speaker, ends, event, hello, stream},
};
use axum::response::Response;
use std::{
    collections::VecDeque,
    hash::{BuildHasher, RandomState},
    sync::{Arc, Mutex},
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

struct FeedInner<T> {
    tell: broadcast::Sender<Item<T>>,
    past: Mutex<(u64, VecDeque<Item<T>>)>,
    born: String,
    keep: usize,
}
pub struct Feed<T>(Arc<FeedInner<T>>);
impl<T> Clone for Feed<T> {
    fn clone(&self) -> Feed<T> {
        Feed(self.0.clone())
    }
}

struct Watching<T, F> {
    heard: Receiver<Item<T>>,
    missed: Vec<Arc<T>>,
    at: u64,
    lost: bool,
    hello: bool,
    idle: bool,
    until: Instant,
    feed: Feed<T>,
    ask: Ask,
    draw: F,
}

impl<T: Send + Sync + 'static> Feed<T> {
    pub fn new(keep: usize) -> Feed<T> {
        let keep = keep.max(1);
        Feed(Arc::new(FeedInner {
            tell: broadcast::channel(keep).0,
            past: Mutex::new((0, VecDeque::new())),
            born: code(RandomState::new().hash_one(0)),
            keep,
        }))
    }

    pub fn at(&self) -> String {
        self.name(self.0.past.lock().unwrap().0)
    }
    fn name(&self, n: u64) -> String {
        format!("{}-{n}", self.0.born)
    }
    pub fn watching(&self) -> usize {
        self.0.tell.receiver_count()
    }

    pub fn send(&self, what: T) {
        let mut past = self.0.past.lock().unwrap();
        past.0 += 1;
        let item = (past.0, Arc::new(what));
        past.1.push_back(item.clone());
        if past.1.len() > self.0.keep {
            past.1.pop_front();
        }
        let _ = self.0.tell.send(item);
    }

    fn since(&self, from: &str) -> Since<T> {
        let past = self.0.past.lock().unwrap();
        let from = from
            .split_once('-')
            .filter(|(b, _)| *b == self.0.born)
            .and_then(|(_, n)| n.parse::<u64>().ok())
            .filter(|n| *n <= past.0 && past.0 - n <= past.1.len() as u64);
        (self.0.tell.subscribe(), past.0, from.map(|n| past.1.iter().filter(|x| x.0 > n).map(|x| x.1.clone()).collect()))
    }

    pub fn stream(&self, ask: Ask, draw: impl for<'a> Fn(&'a Ask, &T) -> Option<Patch<'a>> + Send + 'static) -> Response {
        let header = said(&ask.headers, "last-event-id");
        let from = if !header.is_empty() { header.to_string() } else { ask.query("at").into_owned() };
        let (heard, at, missed) = self.since(&from);
        let watching = Watching {
            heard,
            lost: missed.is_none(),
            missed: missed.unwrap_or_default(),
            at,
            hello: true,
            idle: false,
            until: ends(&ask),
            feed: self.clone(),
            ask: ask.clone(),
            draw,
        };
        stream(&ask, watching)
    }
}

impl<T: Send + Sync + 'static, F: for<'a> Fn(&'a Ask, &T) -> Option<Patch<'a>> + Send + 'static> Speaker for Watching<T, F> {
    fn rests(&self) -> bool {
        self.idle
    }
    async fn next(&mut self) -> Option<String> {
        if std::mem::take(&mut self.hello) {
            let missed = std::mem::take(&mut self.missed);
            return Some(format!("retry: 1000\n{}{}", hello(&self.ask), self.told(&missed)));
        }
        self.idle = false;
        loop {
            let next = tokio::select! { x = timeout(QUIET, self.heard.recv()) => x, _ = sleep_until(self.until) => return None, _ = self.ask.surface.stopped() => return None };
            let mut got = match next {
                Err(_) => {
                    self.idle = true;
                    return Some(STILL_HERE.into());
                }
                Ok(Err(RecvError::Closed)) => return None,
                Ok(Err(RecvError::Lagged(_))) => {
                    self.at = self.feed.0.past.lock().unwrap().0;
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
                    Err(TryRecvError::Lagged(_)) => {
                        self.at = self.feed.0.past.lock().unwrap().0;
                        self.lost = true
                    }
                    Err(_) => break,
                }
            }
            let said = self.told(&got);
            if !said.is_empty() {
                return Some(said);
            }
        }
    }
}
impl<T: Send + Sync + 'static, F: for<'a> Fn(&'a Ask, &T) -> Option<Patch<'a>>> Watching<T, F> {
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
