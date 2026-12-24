use crate::changes::{Changes, Place, Topic, topic};
use std::{
    any::{Any, TypeId},
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    fmt::Display,
    future::Future,
    hash::{BuildHasher, Hash, RandomState},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::OnceCell;

type Value = Arc<dyn Any + Send + Sync>;
pub(crate) fn clock() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// What a part read while it was drawn.
#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Used {
    pub topics: BTreeSet<Topic>,
    pub until: Option<u64>,
    pub loose: bool,
    pub personal: bool,
    pub names: Vec<String>,
    pub title: Option<String>,
}
impl Used {
    pub(crate) fn add(&mut self, u: &Used) {
        self.topics.extend(&u.topics);
        self.until = self.until.into_iter().chain(u.until).min();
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
    PART.scope(RefCell::default(), async {
        let t = f.await;
        (t, PART.with(|u| u.take()))
    })
    .await
}
/// Runs something with every read made again, and nothing kept from it.
pub(crate) async fn anew<T>(f: impl Future<Output = T>) -> T {
    ANEW.scope((), f).await
}
pub(crate) fn titled(t: &str) {
    let _ = PART.try_with(|p| p.borrow_mut().title = Some(t.into()));
}
pub(crate) fn until(when: surface_view::Moment) {
    note(&Used { until: Some(when.0.max(0) as u64 * 1000), ..Default::default() });
}
pub(crate) fn note(u: &Used) -> bool {
    PART.try_with(|p| p.borrow_mut().add(u)).is_ok()
}

pub(crate) struct Kept {
    since: Place,
    born: u64,
    used: Used,
    cell: OnceCell<Value>,
    weight: usize,
}
#[derive(Default)]
struct Shelf {
    new: HashMap<u128, Arc<Kept>>,
    old: HashMap<u128, Arc<Kept>>,
    weight: usize,
}

/// How many reads were made and how many were saved, for a health page or a test.
#[derive(Default)]
pub struct Counts {
    pub made: AtomicU64,
    pub rounds: AtomicU64,
    pub reused: AtomicU64,
    pub drawn: AtomicU64,
    pub left: AtomicU64,
    pub watching: AtomicU64,
}
impl Counts {
    /// What one answer took, for the timings a browser shows beside it.
    pub(crate) fn said(&self) -> String {
        [("made", &self.made), ("rounds", &self.rounds), ("kept", &self.reused), ("drawn", &self.drawn), ("left", &self.left)]
            .map(|(n, c)| format!("{n};desc={}", c.load(Relaxed)))
            .join(", ")
    }
}

pub(crate) struct Reads {
    by: [RandomState; 2],
    shelf: Mutex<Shelf>,
    most: usize,
    pub changes: Changes,
    pub counts: Counts,
}

/// What one person has just changed. It travels with them, so a copy of the server that has not heard yet does not show them the page as it was.
#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Mine {
    pub order: u64,
    pub at: u64,
    pub when: u64,
    pub topics: BTreeSet<Topic>,
    pub all: bool,
}
const TOPICS: usize = 16;
impl Mine {
    pub(crate) fn read(text: &str) -> Option<Mine> {
        let mut p = text.split('.');
        let mut n = || u64::from_str_radix(p.next()?, 36).ok();
        let (order, at, when) = (n()?, n()?, n()?);
        let rest = text.split('.').nth(3)?;
        Some(Mine {
            order,
            at,
            when,
            all: rest == "all",
            topics: rest.split('-').filter_map(|t| u64::from_str_radix(t, 36).ok()).collect(),
        })
    }
    pub(crate) fn text(&self) -> String {
        format!(
            "{}.{}.{}.{}",
            code(self.order),
            code(self.at),
            code(self.when),
            if self.all || self.topics.len() > TOPICS {
                "all".into()
            } else {
                self.topics.iter().map(|t| code(*t)).collect::<Vec<_>>().join("-")
            }
        )
    }
    fn touches(&self, topics: &BTreeSet<Topic>) -> bool {
        !topics.is_empty() && (self.all || !self.topics.is_disjoint(topics))
    }
}

pub(crate) fn code(mut n: u64) -> String {
    let mut s = vec![];
    loop {
        s.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

/// How far two servers' clocks may be apart.
const SKEW: u64 = 2_000;

impl Reads {
    pub(crate) fn new(changes: Changes, most: usize) -> Reads {
        Reads { by: [RandomState::new(), RandomState::new()], shelf: Mutex::default(), most, changes, counts: Counts::default() }
    }
    /// Keyed by a secret, because part of a name can be chosen by whoever is asking.
    pub(crate) fn key(&self, x: impl Hash) -> u128 {
        (self.by[0].hash_one(&x) as u128) << 64 | self.by[1].hash_one(&x) as u128
    }

    /// Whether something read here or elsewhere can be shown to this person now.
    pub(crate) fn stands(&self, used: &Used, since: Place, born: Option<u64>, mine: Option<&Mine>) -> bool {
        if used.loose || used.until.is_some_and(|u| u <= clock()) {
            return false;
        }
        if used.until.is_none() && !used.topics.is_empty() && !self.changes.hears() {
            return false;
        }
        let topics: Vec<Topic> = used.topics.iter().copied().collect();
        if !self.changes.untouched(&topics, since) {
            return false;
        }
        mine.is_none_or(|m| {
            !m.touches(&used.topics) || born.is_some_and(|b| b > m.when + SKEW) || {
                let p = self.changes.place();
                p.order == m.order && p.at >= m.at
            }
        })
    }
    fn find(&self, key: u128) -> Option<Arc<Kept>> {
        let s = self.shelf.lock().unwrap();
        s.new.get(&key).or_else(|| s.old.get(&key)).cloned()
    }
    fn keep(&self, key: u128, k: Arc<Kept>) {
        let mut s = self.shelf.lock().unwrap();
        s.weight += k.weight;
        s.new.insert(key, k);
        if s.weight > self.most / 2 {
            s.old = std::mem::take(&mut s.new);
            s.weight = 0
        }
    }
    /// Finds something still right, or makes room for it. Everyone who asks at once waits for the one making it.
    fn claim(&self, key: u128, used: &Used, weight: usize, mine: Option<&Mine>) -> Arc<Kept> {
        if let Some(k) = self.find(key)
            && self.stands(&k.used, k.since, Some(k.born), mine)
        {
            return k;
        }
        let k = Arc::new(Kept { since: self.changes.place(), born: clock(), used: used.clone(), cell: OnceCell::new(), weight });
        self.keep(key, k.clone());
        k
    }
    /// Something already made, with what it used.
    pub(crate) fn made<T: Send + Sync + 'static>(&self, key: u128, mine: Option<&Mine>) -> Option<(Arc<T>, Used, Place)> {
        let k = self.find(key).filter(|k| self.stands(&k.used, k.since, Some(k.born), mine))?;
        Some((k.cell.get()?.clone().downcast().ok()?, k.used.clone(), k.since))
    }
    pub(crate) fn store<T: Send + Sync + 'static>(&self, key: u128, value: Arc<T>, used: Used, since: Place, weight: usize) {
        self.keep(key, Arc::new(Kept { since, born: clock(), used, cell: OnceCell::new_with(Some(value as Value)), weight }));
    }
}

/// What one request has read, so two parts that want the same thing get the same answer.
#[derive(Default)]
pub(crate) struct Own {
    cells: Mutex<HashMap<u128, Arc<OnceCell<Value>>>>,
    apart: Mutex<Used>,
    pub tally: Arc<Counts>,
}
impl Own {
    pub(crate) fn anew(&self) -> Own {
        Own { tally: self.tally.clone(), ..Default::default() }
    }
    /// What was read outside any part. Any part may have been given it.
    pub(crate) fn apart(&self) -> Used {
        self.apart.lock().unwrap().clone()
    }
    /// What was read before a change made here is not what a read after it should get.
    pub(crate) fn forget(&self) {
        self.cells.lock().unwrap().clear()
    }
    fn note(&self, u: &Used) {
        if !note(u) {
            self.apart.lock().unwrap().add(u)
        }
    }
}

/// A read being described. It is made each time unless it says how it stays right.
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
        Reading {
            reads,
            own,
            who,
            mine,
            name,
            used: Used { loose: true, personal: true, ..Default::default() },
            shared: false,
            weight: 4096,
        }
    }
    /// Right until this topic changes. Where changes are not heard, `kept` says how long to trust it.
    pub fn told(mut self, name: impl Display) -> Self {
        self.used.topics.insert(topic(name));
        self.used.loose = false;
        self
    }
    /// Right for this long, or until one of its topics changes.
    pub fn kept(mut self, long: Duration) -> Self {
        self.used.until = Some(clock() + long.as_millis() as u64);
        self.used.loose = false;
        self
    }
    /// The same for everyone. Without this it is kept for the one person asking.
    pub fn shared(mut self) -> Self {
        self.shared = true;
        self.used.personal = false;
        self
    }
    /// About how many bytes it takes to keep.
    pub fn weighs(mut self, bytes: usize) -> Self {
        self.weight = bytes;
        self
    }

    pub async fn get<T: Send + Sync + 'static, E, F: Future<Output = Result<T, E>>>(
        mut self,
        fetch: impl FnOnce() -> F,
    ) -> Result<Arc<T>, E> {
        if self.reads.changes.hears() && !self.used.topics.is_empty() {
            self.used.until = None
        }
        // Nobody was named, so there is no one to keep it for.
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
            // A read that begins once another has ended waited for it, whether or not it had to.
            let round = self.own.tally.rounds.load(Relaxed) + 1;
            let v = fetch().await;
            self.own.tally.rounds.fetch_max(round, Relaxed);
            v.map(|v| Arc::new(v) as Value)
        };
        let cell = self.own.cells.lock().unwrap().entry(key).or_default().clone();
        let mut fresh = false;
        let v = cell
            .get_or_try_init(|| async {
                if self.used.loose {
                    fresh = true;
                    return made().await;
                }
                let k = self.reads.claim(key, &self.used, self.weight, self.mine.as_deref());
                if k.used.until.is_some() {
                    self.own.note(&Used { until: k.used.until, ..Default::default() })
                }
                k.cell
                    .get_or_try_init(|| {
                        fresh = true;
                        made()
                    })
                    .await
                    .cloned()
            })
            .await?
            .clone();
        if !fresh {
            self.reads.counts.reused.fetch_add(1, Relaxed);
            self.own.tally.reused.fetch_add(1, Relaxed);
        }
        Ok(typed(v))
    }
}
/// Such a read is made every time, and a page that follows its topic is never told.
fn unnamed(name: &str) {
    static SAID: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    if SAID.lock().unwrap().insert(name.into()) {
        eprintln!(
            "the read `{name}` names a topic and nobody to keep it for, so nothing follows it: add `.shared()`, or say who is asking with `ask.known_as`"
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
        assert_eq!(
            (t.read(Some("a"), None, |r| r).await, t.read(Some("a"), None, |r| r).await),
            (0, 1),
            "it did not say how it stays right"
        );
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
            (t.read(Some("a"), None, |r| r.told("x").kept(soon)).await, t.read(Some("a"), None, |r| r.told("x").kept(soon)).await),
            (2, 2)
        );
        t.reads.changes.mark(&[topic("x")]);
        assert_eq!(t.read(Some("a"), None, |r| r.told("x").kept(soon)).await, 3, "but its own changes are");
        tokio::time::sleep(soon * 2).await;
        assert_eq!(t.read(Some("a"), None, |r| r.told("x").kept(soon)).await, 4);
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
        assert_eq!(
            t.read(None, Some(&Mine { when: clock() - SKEW * 2, ..mine }), |r| r.told("x").shared()).await,
            1,
            "this was read after it"
        );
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

    #[test]
    fn the_shelf_forgets_rather_than_grows() {
        let r = Reads::new(Changes::alone(), 40_000);
        for n in 0..1000u32 {
            r.store(r.key(n), Arc::new(n), Used::default(), r.changes.place(), 1000)
        }
        let s = r.shelf.lock().unwrap();
        assert!(s.new.len() + s.old.len() <= 42 && s.new.len() + s.old.len() > 15);
    }
}
