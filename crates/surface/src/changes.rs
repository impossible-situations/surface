use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    fmt::Display,
    future::Future,
    hash::{BuildHasher, Hash, Hasher, RandomState},
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    sync::{Notify, watch},
    time::{Instant, sleep, timeout},
};

pub type Topic = u64;
/// Every copy of a server has to give a topic the same number, so this cannot be the standard library's own hash, which may change with the compiler.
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
pub(crate) fn hash(x: impl Hash) -> u64 {
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    x.hash(&mut h);
    h.finish()
}
pub fn topic(name: impl Display) -> Topic {
    hash(name.to_string())
}

/// What changed from one place in the order of changes to another.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    /// Which order this is. A new one means places in the old one say nothing.
    pub order: u64,
    /// Every change before this place has been told.
    pub upto: u64,
    /// Every change made before this was asked for has a place below this one, though some may still be on their way.
    pub head: u64,
    /// The first place this source can still tell of.
    pub from: u64,
    pub topics: Vec<(String, u64)>,
}
pub type Told<'a> = Pin<Box<dyn Future<Output = Result<Batch, String>> + Send + 'a>>;

/// Where changes made by other programs are heard.
pub trait Source: Send + Sync + 'static {
    /// The changes from `at` on. When there are none it waits for up to `wait` before saying so.
    fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_>;
    /// This program has just made a change, so other programs should look.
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
    done: u64,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Alone,
    Unheard,
    Told,
}
struct Inner {
    known: Mutex<Known>,
    tick: watch::Sender<u64>,
    kind: Kind,
    source: Option<Arc<dyn Source>>,
    following: AtomicBool,
    trust: Duration,
    rung: Notify,
    now: watch::Sender<u64>,
}

/// The changes this server knows of, in order. It answers whether something read at one place is still right.
#[derive(Clone)]
pub struct Changes(Arc<Inner>);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub order: u64,
    pub at: u64,
}

const MOST: usize = 200_000;

impl Changes {
    fn new(kind: Kind, source: Option<Arc<dyn Source>>) -> Changes {
        let trust = source.as_ref().map_or(Duration::MAX, |s| s.quiet() * 3);
        let order = RandomState::new().hash_one(0) >> 16;
        Changes(Arc::new(Inner {
            known: Mutex::new(Known { order, at: 1, floor: 0, last: HashMap::new(), heard: None, head: 1, begun: 0, done: 0 }),
            tick: watch::channel(0).0,
            kind,
            source,
            following: AtomicBool::new(false),
            trust,
            rung: Notify::new(),
            now: watch::channel(0).0,
        }))
    }
    /// For a program that is the only copy of itself and the only one that changes its data.
    pub fn alone() -> Changes {
        Changes::new(Kind::Alone, None)
    }
    /// For a program with no way to hear of changes made elsewhere. Its reads are kept only for a time they name.
    pub fn unheard() -> Changes {
        Changes::new(Kind::Unheard, None)
    }
    /// Hears of changes from a source that every copy of this program shares.
    pub fn from(source: impl Source) -> Changes {
        Changes::new(Kind::Told, Some(Arc::new(source)))
    }
    /// Follows the source for as long as the program runs. A surface does this for the changes it is given.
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
                    let mut k = i.known.lock().unwrap();
                    k.begun += 1;
                    (k.order, k.at, k.begun)
                }) else {
                    return;
                };
                let rung = async {
                    let Some(i) = weak.upgrade() else { return };
                    i.rung.notified().await
                };
                let next = tokio::select! {
                    b = timeout(source.quiet() * 2, source.next(order, at, wait)) => b.unwrap_or_else(|_| Err("no answer".into())),
                    // What is being waited for began before the change that rang, so it cannot be relied on to have it.
                    _ = rung, if !wait.is_zero() => { wait = Duration::ZERO; continue }
                };
                wait = source.quiet();
                let Some(i) = weak.upgrade() else { return };
                match next {
                    Ok(b) => Changes(i).apply(b, turn),
                    Err(e) => {
                        eprintln!("changes are not being heard: {e}");
                        i.known.lock().unwrap().heard = None;
                        i.tick.send_modify(|n| *n += 1);
                        drop(i);
                        sleep(Duration::from_millis(500)).await;
                        wait = Duration::ZERO
                    }
                }
            }
        });
    }

    fn apply(&self, b: Batch, turn: u64) {
        let mut k = self.0.known.lock().unwrap();
        let (fresh, before) = (k.heard.is_none(), k.at);
        if b.order != k.order || b.from > k.at || b.upto < k.at {
            *k = Known { order: b.order, at: b.upto, floor: b.from.min(b.upto), last: HashMap::new(), heard: None, ..*k }
        }
        for (t, at) in &b.topics {
            let l = k.last.entry(topic(t)).or_default();
            *l = (*l).max(*at)
        }
        k.at = b.upto;
        k.head = b.head.max(b.upto);
        k.done = turn;
        k.heard = Some(Instant::now());
        k.trim();
        drop(k);
        self.0.now.send_replace(turn);
        if fresh || !b.topics.is_empty() || before != b.upto {
            self.0.tick.send_modify(|n| *n += 1)
        }
    }

    /// Something here has changed. What was read of it before now is out of date.
    pub(crate) fn mark(&self, topics: &[Topic]) {
        let mut k = self.0.known.lock().unwrap();
        let at = k.at;
        for t in topics {
            k.last.insert(*t, at);
        }
        if self.0.source.is_none() {
            k.at += 1
        }
        k.trim();
        drop(k);
        self.0.tick.send_modify(|n| *n += 1);
    }
    /// The place by which every change made here so far has been told. It waits a moment for the source to say.
    pub(crate) async fn catch_up(&self) -> Place {
        let Some(s) = &self.0.source else { return self.place() };
        let began = self.0.known.lock().unwrap().begun;
        s.ring();
        self.0.rung.notify_one();
        let mut now = self.0.now.subscribe();
        let heard = timeout(Duration::from_millis(75), now.wait_for(|turn| *turn > began)).await.is_ok_and(|r| r.is_ok());
        let k = self.0.known.lock().unwrap();
        Place { order: k.order, at: if heard { k.head } else { u64::MAX } }
    }
    /// Whether every change made before now is told within `most`, those held back by an older transaction included.
    pub(crate) async fn all_told(&self, most: Duration) -> bool {
        let told = async {
            let mut tick = self.watch();
            let head = loop {
                let p = self.catch_up().await;
                if p.at != u64::MAX {
                    break p;
                }
            };
            while matches!(self.place(), p if p.order == head.order && p.at < head.at) {
                if tick.changed().await.is_err() {
                    return;
                }
            }
        };
        timeout(most, told).await.is_ok()
    }

    pub fn place(&self) -> Place {
        let k = self.0.known.lock().unwrap();
        Place { order: k.order, at: k.at }
    }
    /// Whether every change is heard here, so silence means nothing has changed.
    pub fn hears(&self) -> bool {
        match self.0.kind {
            Kind::Alone => true,
            Kind::Unheard => false,
            Kind::Told => self.0.known.lock().unwrap().heard.is_some_and(|h| h.elapsed() < self.0.trust),
        }
    }
    /// Whether nothing told of here has touched these since they were read.
    pub fn untouched(&self, topics: &[Topic], since: Place) -> bool {
        let k = self.0.known.lock().unwrap();
        since.order == k.order && since.at >= k.floor && topics.iter().all(|t| k.last.get(t).is_none_or(|l| *l < since.at))
    }
    pub(crate) fn watch(&self) -> watch::Receiver<u64> {
        self.0.tick.subscribe()
    }
}

impl Known {
    /// Forgetting a change means nothing read before it can be vouched for.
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

/// Changes kept in memory by the program that makes them, for others to follow. Give `after` to whoever asks, as JSON.
pub struct Log {
    order: u64,
    most: usize,
    past: Mutex<(u64, VecDeque<(String, u64)>)>,
    news: Notify,
}
impl Log {
    pub fn new(most: usize) -> Arc<Log> {
        Arc::new(Log { order: RandomState::new().hash_one(0) >> 16, most, past: Mutex::new((1, VecDeque::new())), news: Notify::new() })
    }
    pub fn tell(&self, topics: impl IntoIterator<Item = impl Display>) {
        let mut p = self.past.lock().unwrap();
        let at = p.0;
        p.1.extend(topics.into_iter().map(|t| (t.to_string(), at)));
        p.0 += 1;
        while p.1.len() > self.most {
            let old = p.1[0].1;
            while p.1.front().is_some_and(|x| x.1 == old) {
                p.1.pop_front();
            }
        }
        drop(p);
        self.news.notify_waiters();
    }
    fn now(&self, order: u64, at: u64) -> Batch {
        let p = self.past.lock().unwrap();
        let topics = if order == self.order { p.1.iter().filter(|x| x.1 >= at).cloned().collect() } else { vec![] };
        Batch {
            order: self.order,
            upto: p.0,
            head: p.0,
            from: p.1.front().map_or(p.0, |x| x.1).min(if p.1.len() < self.most { 1 } else { u64::MAX }),
            topics,
        }
    }
    pub async fn after(&self, order: u64, at: u64, wait: Duration) -> Batch {
        let news = self.news.notified();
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
impl Source for Arc<Log> {
    fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_> {
        Box::pin(async move { Ok(self.after(order, at, wait).await) })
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
        let (a, b, first) = (topic("a"), topic("b"), c.place());
        assert!(c.untouched(&[a, b], first));
        c.mark(&[a]);
        assert!(!c.untouched(&[a], first) && c.untouched(&[b], first) && c.untouched(&[a], c.place()));
        assert!(!c.untouched(&[b], Place { order: first.order + 1, ..first }), "a place in another order says nothing");
    }

    #[test]
    fn forgetting_a_change_is_never_taken_for_none() {
        let c = Changes::alone();
        let first = c.place();
        for n in 0..=MOST {
            c.mark(&[topic(n)])
        }
        assert!(!c.untouched(&[topic("never changed")], first), "too long ago to vouch for");
        assert!(c.untouched(&[topic("never changed")], c.place()));
    }

    #[tokio::test]
    async fn a_change_still_being_made_elsewhere_holds_the_place_back() {
        let (c, tx) = scripted().await;
        heard(&c, &tx, Ok(batch(50, &[]))).await;
        let read = c.place();
        c.mark(&[topic("a")]);
        assert!(!c.untouched(&[topic("a")], c.place()), "read again until the order has moved past it");
        heard(&c, &tx, Ok(batch(58, &[("a", 57)]))).await;
        assert!(!c.untouched(&[topic("a")], read) && c.untouched(&[topic("a")], c.place()));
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
        let (at, read, mut w) = (a.place(), b.place(), b.watch());
        assert_eq!(at, read);
        w.borrow_and_update();
        log.tell(["x"]);
        w.changed().await.unwrap();
        assert!(!b.untouched(&[topic("x")], read) && b.untouched(&[topic("y")], read) && b.untouched(&[topic("x")], b.place()));
        for n in 0..9 {
            log.tell([n])
        }
        assert!(log.now(log.order, 1).from > 1, "it says when it can no longer tell of everything");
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
        assert!(p.at == log.now(0, 0).upto && a.untouched(&[topic("x")], a.place()));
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
        assert!(c.hears() && !c.untouched(&[topic("a")], Place { order: 7, at: 50 }), "changes were missed");
    }
}
