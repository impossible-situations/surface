use crate::{
  changes::{Changes, Cursor, Topic, topic},
  shelf::{Identity, Sharded},
};
use std::{
  any::{Any, TypeId},
  cell::RefCell,
  collections::{BTreeSet, HashMap},
  fmt::Display,
  future::Future,
  hash::{BuildHasher, Hash, RandomState},
  sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicU64, Ordering::Relaxed},
  },
  time::{Duration, SystemTime, UNIX_EPOCH},
};
use surface_view::Moment;
use tokio::sync::{OnceCell, OwnedMutexGuard};

type Value = Arc<dyn Any + Send + Sync>;
pub(crate) fn clock() -> u64 {
  SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Used {
  pub topics: BTreeSet<Topic>,
  pub until: Option<u64>,
  pub heard: bool,
  pub loose: bool,
  pub personal: bool,
  pub names: Vec<String>,
  pub title: Option<String>,
}
impl Used {
  pub(crate) fn add(&mut self, u: &Used) {
    self.topics.extend(&u.topics);
    self.until = self.until.into_iter().chain(u.until).min();
    self.heard |= u.heard;
    self.loose |= u.loose;
    self.personal |= u.personal;
    self.names.extend(u.names.iter().cloned());
    if u.title.is_some() {
      self.title.clone_from(&u.title)
    }
  }
}
tokio::task_local! {
    static PART: RefCell<Used>;
    static ANEW: ();
}
pub(crate) async fn noted<T>(f: impl Future<Output = T>) -> (T, Used) {
  PART
    .scope(RefCell::default(), async {
      let t = f.await;
      (t, PART.with(|u| u.take()))
    })
    .await
}
pub(crate) async fn anew<T>(f: impl Future<Output = T>) -> T {
  ANEW.scope((), f).await
}
pub(crate) fn titled(t: &str) {
  let _ = PART.try_with(|p| p.borrow_mut().title = Some(t.into()));
}
pub(crate) fn note(u: &Used) -> bool {
  PART.try_with(|p| p.borrow_mut().add(u)).is_ok()
}

struct Record {
  since: Cursor,
  born: u64,
  used: Used,
  cell: OnceCell<Value>,
}

#[derive(Default, Debug)]
pub struct Counts {
  pub made: AtomicU64,
  pub rounds: AtomicU64,
  pub reused: AtomicU64,
  pub drawn: AtomicU64,
  pub left: AtomicU64,
  pub watching: AtomicU64,
}
impl Counts {
  pub(crate) fn said(&self) -> String {
    [("made", &self.made), ("rounds", &self.rounds), ("kept", &self.reused), ("drawn", &self.drawn), ("left", &self.left)]
      .map(|(n, c)| format!("{n};desc={}", c.load(Relaxed)))
      .join(", ")
  }
}

struct Drawing {
  gates: HashMap<u128, Weak<tokio::sync::Mutex<()>>, Identity>,
  prune_at: usize,
}
impl Drawing {
  fn new() -> Drawing {
    Drawing { gates: HashMap::with_hasher(Identity), prune_at: 256 }
  }
}

pub(crate) struct Reads {
  by: [RandomState; 2],
  shelf: Sharded<u128, Arc<Record>>,
  drawing: Mutex<Drawing>,
  pub changes: Changes,
  pub counts: Counts,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Mine {
  pub order: u64,
  pub at: u64,
  pub when: u64,
  pub topics: BTreeSet<Topic>,
  pub all: bool,
}
const COOKIE_HOLDS: usize = 16;
impl Mine {
  pub(crate) fn read(text: &str) -> Option<Mine> {
    let mut p = text.split('.');
    let mut n = || u64::from_str_radix(p.next()?, 36).ok();
    let (order, at, when) = (n()?, n()?, n()?);
    drop(n);
    let rest = p.next()?;
    let all = rest == "all";
    Some(Mine {
      order,
      at,
      when: when.min(clock().saturating_add(SKEW)),
      all,
      topics: if all { BTreeSet::new() } else { rest.split('-').filter_map(|t| u64::from_str_radix(t, 36).ok()).collect() },
    })
  }
  pub(crate) fn text(&self) -> String {
    let all = self.all || self.topics.len() > COOKIE_HOLDS;
    let mut out = String::with_capacity(48 + if all { 3 } else { self.topics.len() * 14 });
    push_code(&mut out, self.order);
    out.push('.');
    push_code(&mut out, self.at);
    out.push('.');
    push_code(&mut out, self.when);
    out.push('.');
    if all {
      out.push_str("all");
    } else {
      for (i, t) in self.topics.iter().enumerate() {
        if i > 0 {
          out.push('-');
        }
        push_code(&mut out, *t);
      }
    }
    out
  }
  fn touches(&self, topics: &BTreeSet<Topic>) -> bool {
    !topics.is_empty() && (self.all || !self.topics.is_disjoint(topics))
  }
}

pub(crate) fn push_code(out: &mut String, mut n: u64) {
  let mut buf = [0u8; 13];
  let mut i = buf.len();
  loop {
    i -= 1;
    buf[i] = b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize];
    n /= 36;
    if n == 0 {
      break;
    }
  }
  out.push_str(std::str::from_utf8(&buf[i..]).expect("ascii"));
}
pub(crate) fn code(n: u64) -> String {
  let mut out = String::with_capacity(13);
  push_code(&mut out, n);
  out
}

const SKEW: u64 = 2_000;

impl Reads {
  pub(crate) fn new(changes: Changes, most: usize) -> Reads {
    Reads {
      by: [RandomState::new(), RandomState::new()],
      shelf: Sharded::new(most),
      drawing: Mutex::new(Drawing::new()),
      changes,
      counts: Counts::default(),
    }
  }
  pub(crate) fn key(&self, x: impl Hash) -> u128 {
    (self.by[0].hash_one(&x) as u128) << 64 | self.by[1].hash_one(&x) as u128
  }

  pub(crate) fn stands(&self, used: &Used, since: Cursor, born: Option<u64>, mine: Option<&Mine>) -> bool {
    if used.loose || used.until.is_some_and(|u| u <= clock()) {
      return false;
    }
    let need = mine
      .filter(|m| m.touches(&used.topics) && !born.is_some_and(|b| b > m.when.saturating_add(SKEW)))
      .map(|m| Cursor { order: m.order, at: m.at });
    self.changes.check(since, &used.topics, used.heard, need)
  }
  fn find(&self, key: u128, mine: Option<&Mine>) -> Option<Arc<Record>> {
    let r = self.shelf.find(key)?;
    self.stands(&r.used, r.since, Some(r.born), mine).then_some(r)
  }
  fn keep(&self, key: u128, r: Record, weight: usize) -> Arc<Record> {
    let r = Arc::new(r);
    self.shelf.keep(key, r.clone(), weight);
    r
  }
  fn claim(&self, key: u128, used: &Used, weight: usize, mine: Option<&Mine>) -> Arc<Record> {
    let shard = self.shelf.shard(key);
    let mut stale = None;
    loop {
      let found = shard.read().unwrap().find(&key);
      if let Some(r) = found {
        if self.stands(&r.used, r.since, Some(r.born), mine) {
          return r;
        }
        stale = Some(r);
      }
      let since = self.changes.cursor();
      let born = clock();
      let mut shelf = shard.write().unwrap();
      if let Some(cur) = shelf.find(&key)
        && stale.as_ref().is_none_or(|prev| !Arc::ptr_eq(&cur, prev))
      {
        drop(shelf);
        if self.stands(&cur.used, cur.since, Some(cur.born), mine) {
          return cur;
        }
        stale = Some(cur);
        continue;
      }
      let r = Arc::new(Record { since, born, used: used.clone(), cell: OnceCell::new() });
      shelf.keep(key, r.clone(), weight);
      return r;
    }
  }
  pub(crate) async fn turn(&self, key: u128) -> Option<OwnedMutexGuard<()>> {
    let gate = {
      let mut drawing = self.drawing.lock().unwrap();
      if drawing.gates.len() > drawing.prune_at {
        drawing.gates.retain(|_, g| g.strong_count() > 0);
        drawing.prune_at = (drawing.gates.len() * 2).max(256);
      }
      drawing.gates.get(&key).and_then(Weak::upgrade).unwrap_or_else(|| {
        let gate = Arc::default();
        drawing.gates.insert(key, Arc::downgrade(&gate));
        gate
      })
    };
    if let Ok(turn) = gate.clone().try_lock_owned() {
      return Some(turn);
    }
    drop(gate.lock().await);
    None
  }
  pub(crate) fn made<T: Send + Sync + 'static>(&self, key: u128, mine: Option<&Mine>) -> Option<(Arc<T>, Used, Cursor)> {
    let r = self.find(key, mine)?;
    Some((r.cell.get()?.clone().downcast().ok()?, r.used.clone(), r.since))
  }
  pub(crate) fn store<T: Send + Sync + 'static>(&self, key: u128, value: Arc<T>, used: Used, since: Cursor, weight: usize) {
    self.keep(key, Record { since, born: clock(), used, cell: OnceCell::new_with(Some(value as Value)) }, weight);
  }
}

type Cell = Arc<OnceCell<(Value, Option<u64>)>>;

#[derive(Default)]
pub(crate) struct Own {
  cells: Mutex<HashMap<u128, Cell, Identity>>,
  apart: Mutex<Used>,
  pub tally: Arc<Counts>,
}
impl Own {
  pub(crate) fn anew(&self) -> Own {
    Own { tally: self.tally.clone(), ..Default::default() }
  }
  pub(crate) fn apart(&self) -> Used {
    self.apart.lock().unwrap().clone()
  }
  pub(crate) fn forget(&self) {
    self.cells.lock().unwrap().clear()
  }
  pub(crate) fn until(&self, when: Moment) {
    self.note(&Used { until: Some((when.0.max(0) as u64).saturating_mul(1000)), ..Default::default() })
  }
  fn note(&self, u: &Used) {
    if !note(u) {
      self.apart.lock().unwrap().add(u)
    }
  }
}

pub struct Reading<'a> {
  pub(crate) reads: &'a Reads,
  pub(crate) own: &'a Own,
  pub(crate) who: Option<&'a str>,
  pub(crate) mine: Option<Arc<Mine>>,
  name: String,
  used: Used,
  shared: bool,
  weight: usize,
}
impl<'a> Reading<'a> {
  pub(crate) fn new(reads: &'a Reads, own: &'a Own, who: Option<&'a str>, mine: Option<Arc<Mine>>, name: String) -> Reading<'a> {
    Reading { reads, own, who, mine, name, used: Used { loose: true, personal: true, ..Default::default() }, shared: false, weight: 4096 }
  }
  pub fn told(mut self, name: impl Display) -> Self {
    self.used.topics.insert(topic(name));
    self.used.loose = false;
    self
  }
  pub fn ttl(mut self, long: Duration) -> Self {
    let ms = u64::try_from(long.as_millis()).unwrap_or(u64::MAX);
    self.used.until = Some(clock().saturating_add(ms));
    self.used.loose = false;
    self
  }
  pub fn shared(mut self) -> Self {
    self.shared = true;
    self.used.personal = false;
    self
  }
  pub fn weight(mut self, bytes: usize) -> Self {
    self.weight = bytes;
    self
  }

  pub async fn get<T: Send + Sync + 'static, E, F: Future<Output = Result<T, E>>>(
    mut self,
    fetch: impl FnOnce() -> F,
  ) -> Result<Arc<T>, E> {
    self.used.heard = self.used.until.is_none() && !self.used.topics.is_empty();
    let known = self.shared || self.who.is_some();
    if !known {
      self.used.loose = true
    }
    if !known && !self.used.topics.is_empty() && (cfg!(debug_assertions) || cfg!(feature = "tools")) {
      unnamed(&self.name)
    }
    if cfg!(debug_assertions) || cfg!(feature = "tools") {
      self.used.names.push(self.name.clone())
    }
    self.own.note(&self.used);
    let key = self.reads.key((TypeId::of::<T>(), &self.name, if self.shared { None } else { self.who }));
    if ANEW.try_with(|_| ()).is_ok() {
      return fetch().await.map(Arc::new);
    }
    let made = || async {
      self.reads.counts.made.fetch_add(1, Relaxed);
      self.own.tally.made.fetch_add(1, Relaxed);
      let round = self.own.tally.rounds.load(Relaxed) + 1;
      let v = fetch().await;
      self.own.tally.rounds.fetch_max(round, Relaxed);
      v.map(|v| Arc::new(v) as Value)
    };
    let cell = self.own.cells.lock().unwrap().entry(key).or_default().clone();
    let mut fresh = false;
    let (v, until) = cell
      .get_or_try_init(|| async {
        if self.used.loose {
          fresh = true;
          return made().await.map(|v| (v, None));
        }
        let r = self.reads.claim(key, &self.used, self.weight, self.mine.as_deref());
        r.cell
          .get_or_try_init(|| {
            fresh = true;
            made()
          })
          .await
          .cloned()
          .map(|v| (v, r.used.until))
      })
      .await?
      .clone();
    if until.is_some() {
      self.own.note(&Used { until, ..Default::default() });
    }
    if !fresh {
      self.reads.counts.reused.fetch_add(1, Relaxed);
      self.own.tally.reused.fetch_add(1, Relaxed);
    }
    Ok(typed(v))
  }
}
fn unnamed(name: &str) {
  static SAID: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
  if SAID.lock().unwrap().insert(name.into()) {
    eprintln!(
      "the read `{name}` names a topic and nobody to keep it for, so nothing follows it: add `.shared()`, or say who is asking with `ask.as_user`"
    )
  }
}
fn typed<T: Send + Sync + 'static>(v: Value) -> Arc<T> {
  v.downcast().expect("the key holds the type")
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::sync::atomic::AtomicU32;

  struct Try {
    reads: Reads,
    asked: AtomicU32,
  }
  impl Try {
    fn new(c: Changes) -> Try {
      Try { reads: Reads::new(c, 1 << 20), asked: AtomicU32::new(0) }
    }
    async fn read(&self, who: Option<&str>, mine: Option<&Mine>, how: impl for<'a> FnOnce(Reading<'a>) -> Reading<'a>) -> u32 {
      let own = Own::default();
      *how(Reading::new(&self.reads, &own, who, mine.cloned().map(Arc::new), "n".into()))
        .get(|| async {
          tokio::task::yield_now().await;
          Ok::<_, ()>(self.asked.fetch_add(1, Relaxed))
        })
        .await
        .unwrap()
    }
  }

  #[tokio::test]
  async fn a_read_is_made_again_only_when_it_has_to_be() {
    let t = Try::new(Changes::alone());
    assert_eq!((t.read(Some("a"), None, |r| r).await, t.read(Some("a"), None, |r| r).await), (0, 1), "it did not say how it stays right");
    assert_eq!((t.read(Some("a"), None, |r| r.told("x")).await, t.read(Some("a"), None, |r| r.told("x")).await), (2, 2));
    assert_eq!(t.read(Some("b"), None, |r| r.told("x")).await, 3, "another person's is their own");
    assert_eq!((t.read(None, None, |r| r.told("x")).await, t.read(None, None, |r| r.told("x")).await), (4, 5), "nobody was named");
    assert_eq!((t.read(None, None, |r| r.told("x").shared()).await, t.read(Some("a"), None, |r| r.told("x").shared()).await), (6, 6));
    t.reads.changes.mark(&[topic("x")]);
    assert_eq!((t.read(Some("a"), None, |r| r.told("x")).await, t.read(Some("a"), None, |r| r.told("x")).await), (7, 7));
  }

  #[tokio::test]
  async fn where_changes_are_not_heard_only_time_vouches_for_a_read() {
    let t = Try::new(Changes::unheard());
    assert_eq!((t.read(Some("a"), None, |r| r.told("x")).await, t.read(Some("a"), None, |r| r.told("x")).await), (0, 1));
    let soon = Duration::from_millis(60);
    assert_eq!(
      (t.read(Some("a"), None, |r| r.told("x").ttl(soon)).await, t.read(Some("a"), None, |r| r.told("x").ttl(soon)).await),
      (2, 2)
    );
    t.reads.changes.mark(&[topic("x")]);
    assert_eq!(t.read(Some("a"), None, |r| r.told("x").ttl(soon)).await, 3, "but its own changes are");
    tokio::time::sleep(soon * 2).await;
    assert_eq!(t.read(Some("a"), None, |r| r.told("x").ttl(soon)).await, 4);
  }

  #[tokio::test]
  async fn time_vouches_for_no_read_but_its_own() {
    let t = Try::new(Changes::unheard());
    let (_, used) = noted(async {
      t.read(Some("a"), None, |r| r.told("x")).await;
      t.read(Some("a"), None, |r| r.ttl(Duration::from_secs(60))).await
    })
    .await;
    assert!(used.until.is_some() && !t.reads.stands(&used, t.reads.changes.cursor(), None, None));
  }

  #[tokio::test]
  async fn a_person_never_sees_the_page_from_before_their_own_change() {
    let t = Try::new(Changes::alone());
    t.read(None, None, |r| r.told("x").shared()).await;
    let mine = Mine { order: 1, at: 9, when: clock(), topics: [topic("x")].into(), all: false };
    assert_eq!(Mine::read(&mine.text()), Some(mine.clone()));
    assert_eq!(t.read(None, Some(&mine), |r| r.told("x").shared()).await, 1, "another copy made the change");
    assert_eq!(
      t.read(None, Some(&Mine { topics: [topic("y")].into(), ..mine.clone() }), |r| r.told("x").shared()).await,
      1,
      "it is about something else"
    );
    assert_eq!(t.read(None, Some(&Mine { when: clock() - SKEW * 2, ..mine }), |r| r.told("x").shared()).await, 1, "this was read after it");
  }

  #[tokio::test]
  async fn people_who_ask_together_wait_for_one_read() {
    let t = Try::new(Changes::alone());
    let all = futures_util::future::join_all((0..50).map(|_| t.read(None, None, |r| r.told("x").shared()))).await;
    assert!(all.iter().all(|n| *n == 0));
  }

  #[tokio::test]
  async fn what_a_part_read_is_noted_for_it() {
    let t = Try::new(Changes::alone());
    let (_, u) = noted(async {
      t.read(Some("a"), None, |r| r.told("x")).await;
      t.read(None, None, |r| r.told("y").shared()).await
    })
    .await;
    assert!(u.topics == [topic("x"), topic("y")].into() && !u.loose && u.personal);
    let (_, u) = noted(async { t.read(Some("a"), None, |r| r).await }).await;
    assert!(u.loose);
  }

  #[tokio::test]
  async fn a_second_part_in_one_request_inherits_the_cached_expiry() {
    let t = Try::new(Changes::alone());
    let (_, first) = noted(t.read(None, None, |r| r.ttl(Duration::from_secs(10)).shared())).await;
    let own = Own::default();
    let read = || {
      Reading::new(&t.reads, &own, None, None, "n".into())
        .ttl(Duration::from_secs(60))
        .shared()
        .get(|| async { Ok::<_, ()>(t.asked.fetch_add(1, Relaxed)) })
    };
    let (_, u1) = noted(read()).await;
    let (_, u2) = noted(read()).await;
    assert_eq!((u1.until, u2.until), (first.until, first.until));
  }
}
