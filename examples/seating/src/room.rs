use std::{
  collections::{BTreeMap, hash_map::RandomState},
  hash::BuildHasher,
  sync::{Arc, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard},
  time::{Duration, Instant},
};
use surface::{Feed, view::View};

const KINDS: [&str; 16] = [
  "Amber", "Brave", "Calm", "Clever", "Coral", "Dusty", "Gentle", "Hazel", "Jolly", "Lucky", "Mellow", "Misty", "Nimble", "Olive", "Quiet",
  "Sunny",
];
const ANIMALS: [&str; 16] = [
  "Badger", "Bilby", "Crane", "Dingo", "Falcon", "Finch", "Gecko", "Heron", "Ibis", "Koala", "Lemur", "Magpie", "Otter", "Puffin",
  "Quokka", "Wombat",
];

pub const TABLES: usize = 6;
pub const PLACES: usize = 6;
const MOST: usize = 24;
const AWAY: Duration = Duration::from_secs(60);

pub enum Told {
  Here,
  Seat(usize, String),
  At { who: String, id: String, name: String, tint: u64, table: usize, x: u32, y: u32, rendered: OnceLock<View> },
  Gone(String),
}
pub struct Person {
  pub id: String,
  pub name: String,
  pub tint: u64,
  pub program: bool,
  pub at: Option<(usize, u32, u32)>,
  until: Instant,
}
#[derive(Clone, Default)]
pub struct Seat {
  pub who: Option<String>,
  pub version: u32,
}
pub enum Refused {
  Full,
  Held(String),
}

pub struct Room {
  pub feed: Feed<Told>,
  names: RandomState,
  plan: RwLock<Laid>,
}
pub struct Laid {
  pub people: BTreeMap<String, Person>,
  pub seats: Vec<Seat>,
  open: BTreeMap<String, u32>,
}
impl Laid {
  pub fn is_away(&self, key: &str) -> bool {
    !self.open.contains_key(key)
  }
  pub fn seat_of(&self, key: &str) -> Option<usize> {
    self.seats.iter().position(|s| s.who.as_deref() == Some(key))
  }
}

impl Room {
  pub fn new() -> Room {
    let plan = Laid { people: BTreeMap::new(), seats: vec![Seat::default(); TABLES * PLACES], open: BTreeMap::new() };
    Room { feed: Feed::new(1024), names: RandomState::new(), plan: plan.into() }
  }
  pub fn plan(&self) -> RwLockReadGuard<'_, Laid> {
    self.plan.read().unwrap()
  }
  fn plan_mut(&self) -> RwLockWriteGuard<'_, Laid> {
    self.plan.write().unwrap()
  }
  pub fn person(&self, key: &str) -> Person {
    let n = self.names.hash_one(key);
    let name = format!("{} {}", KINDS[n as usize % 16], ANIMALS[(n >> 4) as usize % 16]);
    Person { id: format!("{n:x}"), name, tint: (n >> 8) % 6 + 1, program: false, at: None, until: Instant::now() + AWAY }
  }

  fn welcome(&self, plan: &mut Laid, key: &str) -> Option<bool> {
    let added = !plan.people.contains_key(key);
    if added {
      if key.is_empty() || plan.people.len() >= MOST {
        return None;
      }
      plan.people.insert(key.into(), self.person(key));
    }
    plan.people.get_mut(key)?.until = Instant::now() + AWAY;
    Some(added)
  }
  pub fn seen(&self, key: &str) {
    let mut plan = self.plan_mut();
    if self.welcome(&mut plan, key) == Some(true) {
      self.feed.send(Told::Here);
    }
  }
  pub fn point(&self, key: &str, at: Option<(usize, u32, u32)>) {
    let mut plan = self.plan_mut();
    let Some(person) = plan.people.get_mut(key) else { return };
    person.until = Instant::now() + AWAY;
    if person.at == at {
      return;
    }
    let was = std::mem::replace(&mut person.at, at);
    let ev = match at {
      Some((table, x, y)) => Told::At {
        who: key.into(),
        id: person.id.clone(),
        name: person.name.clone(),
        tint: person.tint,
        table,
        x,
        y,
        rendered: OnceLock::new(),
      },
      None => Told::Gone(person.id.clone()),
    };
    drop(plan);
    self.feed.send(ev);
    if was.map(|x| x.0) != at.map(|x| x.0) {
      self.feed.send(Told::Here);
    }
  }
  pub fn sit(&self, key: &str, seat: usize, by: &str) -> Result<Option<usize>, Refused> {
    let mut plan = self.plan_mut();
    let added = self.welcome(&mut plan, key).ok_or(Refused::Full)?;
    if let Some(who) = plan.seats[seat].who.clone() {
      if added {
        self.feed.send(Told::Here);
      }
      return if who == key { Ok(None) } else { Err(Refused::Held(plan.people.get(&who).map_or(String::new(), |p| p.name.clone()))) };
    }
    let had = self.stand_up(&mut plan, key, by);
    self.set(&mut plan, seat, Some(key.into()), by);
    self.feed.send(Told::Here);
    Ok(had)
  }
  pub fn stand(&self, key: &str, seat: usize, by: &str) {
    let mut plan = self.plan_mut();
    if plan.seat_of(key) == Some(seat) {
      self.set(&mut plan, seat, None, by);
      self.feed.send(Told::Here);
    }
  }
  fn stand_up(&self, plan: &mut Laid, key: &str, by: &str) -> Option<usize> {
    let seat = plan.seat_of(key)?;
    self.set(plan, seat, None, by);
    Some(seat)
  }
  fn set(&self, plan: &mut Laid, seat: usize, who: Option<String>, by: &str) {
    let version = plan.seats[seat].version + 1;
    plan.seats[seat] = Seat { who, version };
    self.feed.send(Told::Seat(seat, by.into()));
  }

  fn sweep(&self) {
    let mut plan = self.plan_mut();
    let now = Instant::now();
    let gone: Vec<String> = plan.people.iter().filter(|p| plan.is_away(p.0) && p.1.until < now).map(|p| p.0.clone()).collect();
    for key in &gone {
      self.stand_up(&mut plan, key, "");
      plan.people.remove(key);
    }
    if !gone.is_empty() {
      self.feed.send(Told::Here);
    }
  }
}

pub struct Watching(Arc<Room>, Option<String>);
impl Watching {
  pub fn new(room: &Arc<Room>, key: &str) -> Watching {
    let mut plan = room.plan_mut();
    let tracked = if let Some(added) = room.welcome(&mut plan, key) {
      let open = plan.open.entry(key.into()).or_default();
      *open += 1;
      if added || *open == 1 {
        room.feed.send(Told::Here);
      }
      Some(key.into())
    } else {
      None
    };
    drop(plan);
    Watching(room.clone(), tracked)
  }
  pub fn room(&self) -> &Room {
    &self.0
  }
}
impl Drop for Watching {
  fn drop(&mut self) {
    let Some(key) = &self.1 else { return };
    let mut plan = self.0.plan_mut();
    if let Some(open) = plan.open.get_mut(key).filter(|n| **n > 1) {
      *open -= 1;
      return;
    }
    plan.open.remove(key);
    let Some(person) = plan.people.get_mut(key) else { return };
    person.until = Instant::now() + AWAY;
    if person.at.take().is_some() {
      self.0.feed.send(Told::Gone(person.id.clone()));
    }
    self.0.feed.send(Told::Here);
  }
}

fn place(seat: usize) -> (usize, f64, f64) {
  let turn = (seat % PLACES) as f64 * std::f64::consts::TAU / PLACES as f64;
  (seat / PLACES, 50.0 + 36.0 * turn.sin(), 50.0 - 36.0 * turn.cos())
}
pub async fn programs(room: Arc<Room>) {
  let mut chance = 7u32;
  let mut pick = move |of: u32| {
    chance = chance.wrapping_mul(1_103_515_245).wrapping_add(12_345);
    (chance >> 8) % of
  };
  let mut going: Vec<(String, usize, u32)> = vec![];
  for (i, name) in ["Lachlan", "Matilda", "Shane"].into_iter().enumerate() {
    let key = format!("program {i}");
    let person = Person { name: name.into(), tint: i as u64 * 2 + 1, program: true, ..room.person(&key) };
    let mut plan = room.plan_mut();
    plan.people.insert(key.clone(), person);
    plan.open.insert(key.clone(), 1);
    drop(plan);
    going.push((key, i * 9, 0));
  }
  let mut every = tokio::time::interval(Duration::from_millis(250));
  loop {
    every.tick().await;
    if room.feed.watching() == 0 {
      continue;
    }
    for (key, seat, rests) in &mut going {
      if *rests > 0 {
        *rests -= 1;
        continue;
      }
      let (table, x, y) = place(*seat);
      let from = room.plan().people[key.as_str()].at.filter(|a| a.0 == table).map_or((50.0, 50.0), |a| (a.1 as f64, a.2 as f64));
      let (dx, dy) = (x - from.0, y - from.1);
      let far = dx.hypot(dy);
      if far > 3.0 {
        let step = (11.0 / far).min(1.0);
        room.point(key, Some((table, (from.0 + dx * step) as u32, (from.1 + dy * step) as u32)));
        continue;
      }
      if pick(3) > 0 && room.sit(key, *seat, "").is_ok() {
        room.point(key, None);
      }
      *rests = 8 + pick(30);
      *seat = pick((TABLES * PLACES) as u32) as usize;
    }
  }
}
pub async fn sweeping(room: Arc<Room>) {
  let mut every = tokio::time::interval(Duration::from_secs(1));
  loop {
    every.tick().await;
    room.sweep();
  }
}
