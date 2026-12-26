use serde::{Deserialize, Serialize};
use std::{
  collections::{BTreeSet, HashMap, VecDeque},
  fmt::{self, Display, Write as _},
  future::Future,
  hash::{BuildHasher, Hash, Hasher, RandomState},
  pin::Pin,
  sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, Ordering::Relaxed},
  },
  time::Duration,
};
use tokio::{
  sync::{Notify, watch},
  time::{Instant, sleep, timeout},
};

pub type Topic = u64;
struct Fnv(u64);
impl Hasher for Fnv {
  fn write(&mut self, b: &[u8]) {
    for x in b {
      self.0 = (self.0 ^ *x as u64).wrapping_mul(0x100_0000_01b3)
    }
  }
  fn finish(&self) -> u64 {
    self.0
  }
}
impl fmt::Write for Fnv {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    self.write(s.as_bytes());
    Ok(())
  }
}
pub(crate) fn hash(x: impl Hash) -> u64 {
  let mut h = Fnv(0xcbf2_9ce4_8422_2325);
  x.hash(&mut h);
  h.finish()
}
pub fn topic(name: impl Display) -> Topic {
  let mut h = Fnv(0xcbf2_9ce4_8422_2325);
  let _ = write!(h, "{name}");
  h.finish()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Batch {
  pub order: u64,
  pub upto: u64,
  pub head: u64,
  pub from: u64,
  pub topics: Vec<(String, u64)>,
}
pub type Told<'a> = Pin<Box<dyn Future<Output = Result<Batch, String>> + Send + 'a>>;
pub type Published<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

pub trait Source: Send + Sync + 'static {
  fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_>;
  fn publish<'a>(&'a self, _topics: &'a [String]) -> Published<'a> {
    Box::pin(async { Ok(()) })
  }
  fn ring(&self) {}
  fn quiet(&self) -> Duration {
    Duration::from_secs(2)
  }
}

struct Known {
  order: u64,
  at: u64,
  floor: u64,
  last: HashMap<Topic, u64>,
  heard: Option<Instant>,
  head: u64,
  begun: u64,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
  Alone,
  Unheard,
  Told,
}
struct Inner {
  known: RwLock<Known>,
  tick: watch::Sender<u64>,
  shards: [watch::Sender<u64>; 64],
  reset: watch::Sender<u64>,
  kind: Kind,
  source: Option<Arc<dyn Source>>,
  following: AtomicBool,
  trust: Duration,
  rung: Notify,
  now: watch::Sender<u64>,
}

#[derive(Clone)]
pub struct Changes(Arc<Inner>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cursor {
  pub order: u64,
  pub at: u64,
}

const MOST: usize = 200_000;

impl Changes {
  fn new(kind: Kind, source: Option<Arc<dyn Source>>) -> Changes {
    let trust = source.as_ref().map_or(Duration::MAX, |s| s.quiet() * 3);
    let order = RandomState::new().hash_one(0) >> 16;
    Changes(Arc::new(Inner {
      known: RwLock::new(Known { order, at: 1, floor: 0, last: HashMap::new(), heard: None, head: 1, begun: 0 }),
      tick: watch::channel(0).0,
      shards: std::array::from_fn(|_| watch::channel(0).0),
      reset: watch::channel(0).0,
      kind,
      source,
      following: AtomicBool::new(false),
      trust,
      rung: Notify::new(),
      now: watch::channel(0).0,
    }))
  }
  pub fn alone() -> Changes {
    Changes::new(Kind::Alone, None)
  }
  pub fn unheard() -> Changes {
    Changes::new(Kind::Unheard, None)
  }
  pub fn from(source: impl Source) -> Changes {
    Changes::new(Kind::Told, Some(Arc::new(source)))
  }
  pub fn follow(&self) {
    let Some(source) = self.0.source.clone() else { return };
    if self.0.following.swap(true, Relaxed) {
      return;
    }
    let weak = Arc::downgrade(&self.0);
    tokio::spawn(async move {
      let mut wait = Duration::ZERO;
      loop {
        let Some((order, at, turn)) = weak.upgrade().map(|i| {
          let mut k = i.known.write().unwrap();
          k.begun += 1;
          (k.order, k.at, k.begun)
        }) else {
          return;
        };
        let rung = async {
          let Some(i) = weak.upgrade() else { return };
          i.rung.notified().await
        };
        let limit = source.quiet().max(Duration::from_millis(50)) * 2;
        let next = tokio::select! {
            b = timeout(limit, source.next(order, at, wait)) => b.unwrap_or_else(|_| Err("no answer".into())),
            _ = rung, if !wait.is_zero() => { wait = Duration::ZERO; continue }
        };
        wait = source.quiet();
        let Some(i) = weak.upgrade() else { return };
        match next {
          Ok(b) => Changes(i).apply(b, turn),
          Err(e) => {
            eprintln!("changes are not being heard: {e}");
            i.known.write().unwrap().heard = None;
            i.reset.send_modify(|n| *n += 1);
            i.tick.send_modify(|n| *n += 1);
            drop(i);
            sleep(Duration::from_millis(500)).await;
            wait = Duration::ZERO
          }
        }
      }
    });
  }

  fn bump_shards(&self, mut mask: u64) {
    while mask != 0 {
      let idx = mask.trailing_zeros() as usize;
      self.0.shards[idx].send_modify(|n| *n += 1);
      mask &= mask - 1;
    }
  }

  fn apply(&self, b: Batch, turn: u64) {
    let mut k = self.0.known.write().unwrap();
    let (fresh, before) = (k.heard.is_none(), k.at);
    let mut reset = fresh;
    if b.order != k.order || b.upto < k.at {
      *k = Known { order: b.order, at: b.upto, floor: b.upto, last: HashMap::new(), heard: None, ..*k };
      reset = true;
    } else if b.from > k.at {
      *k = Known { order: b.order, at: b.upto, floor: b.from.min(b.upto), last: HashMap::new(), heard: None, ..*k };
      reset = true;
    }
    let mut mask = 0u64;
    for (t, at) in &b.topics {
      let id = topic(t);
      mask |= 1u64 << (id & 63);
      let l = k.last.entry(id).or_default();
      *l = (*l).max(*at)
    }
    k.at = b.upto;
    k.head = b.head.max(b.upto);
    k.heard = Some(Instant::now());
    let floor_before = k.floor;
    k.trim();
    if k.floor != floor_before {
      reset = true;
    }
    drop(k);
    self.0.now.send_replace(turn);
    if reset {
      self.0.reset.send_modify(|n| *n += 1);
    } else if mask != 0 {
      self.bump_shards(mask);
    }
    if fresh || !b.topics.is_empty() || before != b.upto {
      self.0.tick.send_modify(|n| *n += 1)
    }
  }

  pub(crate) fn mark(&self, topics: &[Topic]) {
    let mut k = self.0.known.write().unwrap();
    let at = k.at;
    let mut mask = 0u64;
    for &t in topics {
      k.last.insert(t, at);
      mask |= 1u64 << (t & 63);
    }
    if self.0.source.is_none() {
      k.at += 1
    }
    let floor_before = k.floor;
    k.trim();
    let trimmed = k.floor != floor_before;
    drop(k);
    if trimmed {
      self.0.reset.send_modify(|n| *n += 1);
    } else if mask != 0 {
      self.bump_shards(mask);
    }
    self.0.tick.send_modify(|n| *n += 1);
  }
  pub(crate) async fn announce(&self, names: &[String]) -> Cursor {
    let hashed: Vec<Topic> = names.iter().map(topic).collect();
    self.mark(&hashed);
    if let Some(source) = &self.0.source
      && let Err(e) = source.publish(names).await
    {
      eprintln!("changes could not be published: {e}");
    }
    self.catch_up().await
  }
  pub(crate) async fn catch_up(&self) -> Cursor {
    let Some(s) = &self.0.source else { return self.cursor() };
    let began = self.0.known.read().unwrap().begun;
    s.ring();
    self.0.rung.notify_one();
    let mut now = self.0.now.subscribe();
    let heard = timeout(Duration::from_millis(75), now.wait_for(|turn| *turn > began)).await.is_ok_and(|r| r.is_ok());
    let k = self.0.known.read().unwrap();
    Cursor { order: k.order, at: if heard { k.head } else { u64::MAX } }
  }
  pub(crate) async fn all_told(&self, most: Duration) -> bool {
    let told = async {
      let mut tick = self.watch();
      let head = loop {
        let p = self.catch_up().await;
        if p.at != u64::MAX {
          break p;
        }
      };
      while matches!(self.cursor(), p if p.order == head.order && p.at < head.at) {
        if tick.changed().await.is_err() {
          return;
        }
      }
    };
    timeout(most, told).await.is_ok()
  }

  pub fn cursor(&self) -> Cursor {
    let k = self.0.known.read().unwrap();
    Cursor { order: k.order, at: k.at }
  }
  pub fn hears(&self) -> bool {
    match self.0.kind {
      Kind::Alone => true,
      Kind::Unheard => false,
      Kind::Told => self.0.known.read().unwrap().heard.is_some_and(|h| h.elapsed() < self.0.trust),
    }
  }
  pub fn untouched(&self, topics: impl IntoIterator<Item = Topic>, since: Cursor) -> bool {
    let k = self.0.known.read().unwrap();
    since.order == k.order && since.at >= k.floor && topics.into_iter().all(|t| k.last.get(&t).is_none_or(|l| *l < since.at))
  }
  pub(crate) fn check(&self, since: Cursor, topics: &BTreeSet<Topic>, heard: bool, need: Option<Cursor>) -> bool {
    if heard && self.0.kind == Kind::Unheard {
      return false;
    }
    let k = self.0.known.read().unwrap();
    if heard && self.0.kind == Kind::Told && !k.heard.is_some_and(|h| h.elapsed() < self.0.trust) {
      return false;
    }
    if since.order != k.order || since.at < k.floor {
      return false;
    }
    if let Some(m) = need
      && (k.order != m.order || k.at < m.at)
    {
      return false;
    }
    topics.iter().all(|t| k.last.get(t).is_none_or(|l| *l < since.at))
  }
  pub fn watch(&self) -> watch::Receiver<u64> {
    self.0.tick.subscribe()
  }
  pub(crate) fn watch_reset(&self) -> watch::Receiver<u64> {
    self.0.reset.subscribe()
  }
  pub(crate) fn watch_shard(&self, idx: usize) -> watch::Receiver<u64> {
    self.0.shards[idx & 63].subscribe()
  }
}

impl Known {
  fn trim(&mut self) {
    if self.last.len() <= MOST {
      return;
    }
    let mut all: Vec<u64> = self.last.values().copied().collect();
    let cut = *all.select_nth_unstable(MOST / 2).1;
    self.last.retain(|_, at| *at > cut);
    self.floor = self.floor.max(cut + 1);
  }
}

struct LogState {
  next: u64,
  floor: u64,
  entries: VecDeque<(String, u64)>,
}

struct LogInner {
  order: u64,
  most: usize,
  past: Mutex<LogState>,
  news: Notify,
}
#[derive(Clone)]
pub struct Log(Arc<LogInner>);
impl Log {
  pub fn new(most: usize) -> Log {
    Log(Arc::new(LogInner {
      order: RandomState::new().hash_one(0) >> 16,
      most: most.max(1),
      past: Mutex::new(LogState { next: 1, floor: 1, entries: VecDeque::new() }),
      news: Notify::new(),
    }))
  }
  pub fn tell(&self, topics: impl IntoIterator<Item = impl Display>) {
    let names: Vec<String> = topics.into_iter().map(|t| t.to_string()).collect();
    let mut p = self.0.past.lock().unwrap();
    let at = p.next;
    p.entries.extend(names.into_iter().map(|t| (t, at)));
    p.next += 1;
    while p.entries.len() > self.0.most {
      let old = p.entries[0].1;
      while p.entries.front().is_some_and(|x| x.1 == old) {
        p.entries.pop_front();
      }
      p.floor = p.floor.max(old + 1);
    }
    drop(p);
    self.0.news.notify_waiters();
  }
  fn now(&self, order: u64, at: u64) -> Batch {
    let p = self.0.past.lock().unwrap();
    let topics = if order == self.0.order {
      let (a, b) = p.entries.as_slices();
      if a.last().is_some_and(|x| x.1 >= at) {
        let i = a.partition_point(|x| x.1 < at);
        a[i..].iter().chain(b.iter()).cloned().collect()
      } else {
        let i = b.partition_point(|x| x.1 < at);
        b[i..].to_vec()
      }
    } else {
      vec![]
    };
    Batch { order: self.0.order, upto: p.next, head: p.next, from: p.floor, topics }
  }
  pub async fn after(&self, order: u64, at: u64, wait: Duration) -> Batch {
    let news = self.0.news.notified();
    tokio::pin!(news);
    news.as_mut().enable();
    let now = self.now(order, at);
    if now.order != order || now.upto != at || wait.is_zero() {
      return now;
    }
    let _ = timeout(wait, news).await;
    self.now(order, at)
  }
}
impl Default for Log {
  fn default() -> Log {
    Log::new(10_000)
  }
}
impl Source for Log {
  fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_> {
    Box::pin(async move { Ok(self.after(order, at, wait).await) })
  }
  fn publish<'a>(&'a self, topics: &'a [String]) -> Published<'a> {
    Box::pin(async move {
      self.tell(topics);
      Ok(())
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use tokio::sync::{Mutex as Gate, mpsc};

  struct Script(Gate<mpsc::Receiver<Result<Batch, String>>>);
  impl Source for Script {
    fn next(&self, _: u64, _: u64, _: Duration) -> Told<'_> {
      Box::pin(async {
        match self.0.lock().await.recv().await {
          Some(b) => b,
          None => std::future::pending().await,
        }
      })
    }
    fn quiet(&self) -> Duration {
      Duration::from_millis(100)
    }
  }
  fn batch(upto: u64, topics: &[(&str, u64)]) -> Batch {
    Batch { order: 7, upto, head: upto, from: 1, topics: topics.iter().map(|t| (t.0.into(), t.1)).collect() }
  }
  async fn scripted() -> (Changes, mpsc::Sender<Result<Batch, String>>) {
    let (tx, rx) = mpsc::channel(9);
    let c = Changes::from(Script(Gate::new(rx)));
    c.follow();
    (c, tx)
  }
  async fn heard(c: &Changes, tx: &mpsc::Sender<Result<Batch, String>>, b: Result<Batch, String>) {
    let mut w = c.watch();
    w.borrow_and_update();
    tx.send(b).await.unwrap();
    w.changed().await.unwrap()
  }

  #[test]
  fn a_change_touches_what_was_read_before_it() {
    let c = Changes::alone();
    let (a, b, first) = (topic("a"), topic("b"), c.cursor());
    assert!(c.untouched([a, b], first));
    c.mark(&[a]);
    assert!(!c.untouched([a], first) && c.untouched([b], first) && c.untouched([a], c.cursor()));
    assert!(!c.untouched([b], Cursor { order: first.order + 1, ..first }), "a place in another order says nothing");
  }

  #[test]
  fn forgetting_a_change_is_never_taken_for_none() {
    let c = Changes::alone();
    let first = c.cursor();
    for n in 0..=MOST {
      c.mark(&[topic(n)])
    }
    assert!(!c.untouched([topic("never changed")], first), "too long ago to vouch for");
    assert!(c.untouched([topic("never changed")], c.cursor()));
  }

  #[tokio::test]
  async fn a_change_still_being_made_elsewhere_holds_the_place_back() {
    let (c, tx) = scripted().await;
    heard(&c, &tx, Ok(batch(50, &[]))).await;
    let read = c.cursor();
    c.mark(&[topic("a")]);
    assert!(!c.untouched([topic("a")], c.cursor()), "read again until the order has moved past it");
    heard(&c, &tx, Ok(batch(58, &[("a", 57)]))).await;
    assert!(!c.untouched([topic("a")], read) && c.untouched([topic("a")], c.cursor()));
  }

  #[tokio::test]
  async fn all_is_told_only_once_an_older_transaction_has_finished() {
    let (c, tx) = scripted().await;
    heard(&c, &tx, Ok(batch(50, &[]))).await;
    let every = c.clone();
    let mut told = tokio::spawn(async move { every.all_told(Duration::from_secs(5)).await });
    for _ in 0..10 {
      tx.send(Ok(Batch { head: 60, ..batch(50, &[]) })).await.unwrap();
      assert!(timeout(Duration::from_millis(20), &mut told).await.is_err(), "a change below 60 may still be on its way");
    }
    tx.send(Ok(batch(60, &[("a", 57)]))).await.unwrap();
    assert!(told.await.unwrap());
    assert!(!Changes::from(Log::new(1)).all_told(Duration::from_millis(100)).await, "it follows nothing");
  }

  #[tokio::test]
  async fn two_programs_follow_one_log() {
    let log = Log::new(4);
    let (a, b) = (Changes::from(log.clone()), Changes::from(log.clone()));
    a.follow();
    b.follow();
    for c in [&a, &b] {
      let mut w = c.watch();
      while !c.hears() {
        w.changed().await.unwrap()
      }
    }
    let (at, read, mut w) = (a.cursor(), b.cursor(), b.watch());
    assert_eq!(at, read);
    w.borrow_and_update();
    log.tell(["x"]);
    w.changed().await.unwrap();
    assert!(!b.untouched([topic("x")], read) && b.untouched([topic("y")], read) && b.untouched([topic("x")], b.cursor()));
    for n in 0..9 {
      log.tell([n])
    }
    assert!(log.now(log.0.order, 1).from > 1, "it says when it can no longer tell of everything");
  }

  #[tokio::test]
  async fn a_change_made_here_is_known_by_the_place_it_was_told() {
    let log = Log::new(9);
    let (a, b) = (Changes::from(log.clone()), Changes::from(log.clone()));
    a.follow();
    let mut w = a.watch();
    while !a.hears() {
      w.changed().await.unwrap()
    }
    log.tell(["x"]);
    a.mark(&[topic("x")]);
    let p = a.catch_up().await;
    assert!(p.at == log.now(0, 0).upto && a.untouched([topic("x")], a.cursor()));
    assert_eq!(b.catch_up().await.at, u64::MAX, "it follows nothing, so no place can be named");
  }

  #[tokio::test]
  async fn silence_is_trusted_only_while_the_source_answers() {
    let (c, tx) = scripted().await;
    assert!(!c.hears());
    heard(&c, &tx, Ok(batch(50, &[]))).await;
    assert!(c.hears());
    heard(&c, &tx, Err("gone".into())).await;
    assert!(!c.hears());
    tokio::time::sleep(Duration::from_millis(600)).await;
    heard(&c, &tx, Ok(Batch { from: 60, ..batch(70, &[]) })).await;
    assert!(c.hears() && !c.untouched([topic("a")], Cursor { order: 7, at: 50 }), "changes were missed");
  }

  #[test]
  fn marking_a_topic_wakes_only_its_shard() {
    let c = Changes::alone();
    let t = topic("goods");
    let shard = (t & 63) as usize;
    let hit = c.watch_shard(shard);
    let miss = c.watch_shard(shard ^ 1);
    let reset = c.watch_reset();
    c.mark(&[t]);
    assert!(hit.has_changed().unwrap());
    assert!(!miss.has_changed().unwrap());
    assert!(!reset.has_changed().unwrap());
  }

  #[test]
  fn log_slices_across_ring_wraparound() {
    let log = Log::new(4);
    for n in 1..=7 {
      log.tell([format!("t{n}")]);
    }
    let order = log.0.order;
    for at in 1..=9 {
      let got: Vec<u64> = log.now(order, at).topics.into_iter().map(|x| x.1).collect();
      let want: Vec<u64> = (4..=7).filter(|n| *n >= at).collect();
      assert_eq!(got, want, "at={at}");
    }
  }
}
