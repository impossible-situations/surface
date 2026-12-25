use crate::goods::Item;
use axum::http::HeaderValue;
use std::{
    collections::{HashMap, VecDeque},
    fmt::Write as _,
    hash::{BuildHasher, BuildHasherDefault, DefaultHasher},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};
use surface::{Ask, view::Moment};

pub struct Person {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub off: i64,
}
pub const PEOPLE: [Person; 4] = [
    Person { id: "bronte", name: "Bronte Hollis", about: "Fits out boats. Trade prices, 15% off", off: 15 },
    Person { id: "lachlan", name: "Lachlan Tully", about: "Bought a stair lamp last winter", off: 0 },
    Person { id: "narelle", name: "Narelle Marsh", about: "Runs a small hotel. Trade prices, 10% off", off: 10 },
    Person { id: "darcy", name: "Darcy Penrose", about: "Has never bought a lamp", off: 0 },
];

const IDLE: Duration = Duration::from_secs(2 * 60 * 60);
const MOST: usize = 10_000;
const PRESSES: usize = 32;

#[derive(Clone)]
pub struct Placed {
    pub number: u32,
    pub at: Moment,
    pub count: u32,
    pub total: i64,
}
#[derive(Clone)]
pub struct Session {
    pub person: Option<&'static Person>,
    pub bag: Vec<(Item, u32)>,
    pub orders: Vec<Placed>,
    added: VecDeque<u64>,
    seen: Instant,
}
impl Default for Session {
    fn default() -> Session {
        Session { person: None, bag: vec![], orders: vec![], added: VecDeque::new(), seen: Instant::now() }
    }
}
impl Session {
    pub fn off(&self) -> i64 {
        self.person.map_or(0, |p| p.off)
    }
    pub fn price(&self, full: i64) -> i64 {
        full - full * self.off() / 100
    }
    pub fn count(&self) -> u32 {
        self.bag.iter().map(|l| l.1).sum()
    }
    pub fn is_new(&mut self, press: &str) -> bool {
        if press.is_empty() {
            return true;
        }
        let press = BuildHasherDefault::<DefaultHasher>::default().hash_one(press);
        if self.added.contains(&press) {
            return false;
        }
        self.added.truncate(PRESSES - 1);
        self.added.push_front(press);
        true
    }
    pub fn put(&mut self, item: Item, many: u32) -> bool {
        let fits = many.min(item.left());
        match self.bag.iter_mut().find(|l| l.0 == item) {
            Some(line) => line.1 = fits,
            None => self.bag.push((item, fits)),
        }
        self.bag.retain(|l| l.1 > 0);
        fits == many
    }
}

#[derive(Default)]
pub struct Sessions(Mutex<HashMap<String, Session>>);

fn cookie(ask: &Ask) -> &'static str {
    if ask.is_secure() { "__Host-session" } else { "session" }
}
fn set(ask: &Ask, id: &str, more: &str) -> HeaderValue {
    let secure = if ask.is_secure() { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{}={id}; Path=/; HttpOnly; SameSite=Lax{secure}{more}", cookie(ask)))
        .expect("an id is letters and digits")
}
fn new_id() -> String {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("the system gives random bytes");
    bytes.iter().fold(String::new(), |mut id, b| {
        let _ = write!(id, "{b:02x}");
        id
    })
}

impl Sessions {
    fn all(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.0.lock().unwrap()
    }
    pub fn of(&self, ask: &Ask) -> Session {
        let mut all = self.all();
        let Some(s) = all.get_mut(ask.cookie(cookie(ask))).filter(|s| s.seen.elapsed() < IDLE) else { return Session::default() };
        s.seen = Instant::now();
        s.clone()
    }
    pub fn change(&self, ask: &Ask, change: impl FnOnce(&mut Session)) -> (Session, Option<HeaderValue>) {
        let mut all = self.all();
        let had = ask.cookie(cookie(ask));
        if let Some(s) = all.get_mut(had).filter(|s| s.seen.elapsed() < IDLE) {
            change(s);
            s.seen = Instant::now();
            return (s.clone(), None);
        }
        let mut s = Session::default();
        change(&mut s);
        (s.clone(), Some(set(ask, &Sessions::add(&mut all, s), "")))
    }
    pub fn sign_in(&self, ask: &Ask, person: &'static Person) -> (Session, HeaderValue) {
        let mut all = self.all();
        let had = all.remove(ask.cookie(cookie(ask))).filter(|s| s.seen.elapsed() < IDLE).unwrap_or_default();
        let s = Session { person: Some(person), seen: Instant::now(), ..had };
        (s.clone(), set(ask, &Sessions::add(&mut all, s), ""))
    }
    pub fn sign_out(&self, ask: &Ask) -> HeaderValue {
        self.all().remove(ask.cookie(cookie(ask)));
        set(ask, "", "; Max-Age=0")
    }
    fn add(all: &mut HashMap<String, Session>, s: Session) -> String {
        if all.len() >= MOST {
            all.retain(|_, s| s.seen.elapsed() < IDLE);
            if all.len() >= MOST
                && let Some(oldest) = all.iter().min_by_key(|x| x.1.seen).map(|x| x.0.clone())
            {
                all.remove(&oldest);
            }
        }
        let id = new_id();
        all.insert(id.clone(), s);
        id
    }
}
