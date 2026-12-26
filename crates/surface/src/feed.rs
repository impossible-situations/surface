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
    let missed = from.map(|n| {
      let skip = past.1.len() - (past.0 - n) as usize;
      past.1.range(skip..).map(|x| x.1.clone()).collect()
    });
    (self.0.tell.subscribe(), past.0, missed)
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
        Ok(Err(RecvError::Lagged(_))) => return Some(self.lagged()),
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
          Err(TryRecvError::Lagged(_)) => return Some(self.lagged()),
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
  fn lagged(&mut self) -> String {
    let past = self.feed.0.past.lock().unwrap();
    self.at = past.0;
    self.heard = self.feed.0.tell.subscribe();
    drop(past);
    self.lost = true;
    self.told(&[])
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
  use crate::http::tests::surface;
  use axum::{Router, body::Body, extract::Request, routing::get};
  use futures_util::StreamExt;
  use std::time::Duration;
  use surface_view::View;
  use tower::ServiceExt;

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

  #[tokio::test(start_paused = true)]
  async fn lagging_resets_to_latest_without_replaying_older_items() {
    let feed = Feed::new(2);
    let held = feed.clone();
    let app = surface().around(Router::new().route(
      "/feed",
      get(move |ask: Ask| async move {
        held.stream(ask, |ask, n: &u32| Some(ask.answer().region("list", &View::kept(&format!("<li>{n}</li>")))))
      }),
    ));
    let start = feed.at();
    let body = app.oneshot(Request::builder().uri(format!("/feed?at={start}")).body(Body::empty()).unwrap()).await.unwrap().into_body();
    let mut said = body.into_data_stream().map(|b| String::from_utf8(b.unwrap().to_vec()).unwrap());
    said.next().await.unwrap();
    (1..=5).for_each(|n| feed.send(n));
    let at_five = feed.at();
    assert_eq!(said.next().await.unwrap(), format!("id: {at_five}\nevent: again\ndata:\n\n"));
    assert!(timeout(Duration::from_millis(10), said.next()).await.is_err());
    feed.send(6);
    let next = said.next().await.unwrap();
    assert!(next.starts_with(&format!("id: {}\n", feed.at())), "{next}");
    assert!(next.contains("<li>6</li>") && !next.contains("<li>4</li>") && !next.contains("<li>5</li>"), "{next}");
  }
}
