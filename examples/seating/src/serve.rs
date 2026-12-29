use crate::{
  models::*,
  room::{Laid, PLACES, Person, Refused, Room, TABLES, Told, Watching, programs, sweeping},
};
use axum::{
  Router,
  body::Bytes,
  extract::{Path, State},
  http::{HeaderValue, StatusCode, header},
  response::{IntoResponse, Redirect, Response},
  routing::{get, post},
};
use std::{fmt::Write as _, sync::Arc};
use surface::{Ask, Document, Patch, Surface, http::At, view::View};

type S = State<Arc<Room>>;

fn cookie(ask: &Ask) -> &'static str {
  if ask.is_secure() { "__Host-guest" } else { "guest" }
}
fn me(ask: &Ask) -> &str {
  Some(ask.cookie(cookie(ask))).filter(|k| k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or("")
}
fn new_key() -> String {
  let mut bytes = [0; 16];
  getrandom::fill(&mut bytes).expect("the system gives random bytes");
  bytes.iter().fold(String::new(), |mut key, b| {
    let _ = write!(key, "{b:02x}");
    key
  })
}
fn field(sent: &[u8], name: &str) -> String {
  form_urlencoded::parse(sent).find(|x| x.0 == name).map(|x| x.1.into_owned()).unwrap_or_default()
}
fn short(name: &str) -> String {
  name.split(' ').filter_map(|w| w.chars().next()).collect()
}

fn seat(ask: &Ask, room: &Room, plan: &Laid, n: usize, key: &str) -> View {
  let now = &plan.seats[n];
  let place = format!("table {}, seat {}", n / PLACES + 1, n % PLACES + 1);
  let drawn = |held: Held, who: &Person, version: u32, mine: View| {
    let label = match held {
      Held::Free => format!("Sit at {place}"),
      Held::Mine => format!("Leave {place}"),
      Held::Taken => format!("{}, at {place}", who.name),
    };
    let id = n.to_string();
    let tint = who.tint.to_string();
    ask.view("seat", &Seat { id, place: (n % PLACES).to_string(), version, label, held, short: short(&who.name), tint, mine })
  };
  let (held, who) = match now.who.as_deref() {
    Some(who) if who == key => (Held::Mine, key),
    Some(who) => (Held::Taken, who),
    None => (Held::Free, key),
  };
  let owned;
  let person = match plan.people.get(who) {
    Some(p) => p,
    None => {
      owned = room.person(who);
      &owned
    }
  };
  let mine = if matches!(held, Held::Free) { drawn(Held::Mine, person, now.version, View::default()) } else { View::default() };
  drawn(held, person, now.version, mine)
}
fn pointer(ask: &Ask, p: &Person) -> Option<(usize, View)> {
  let (table, x, y) = p.at?;
  Some((table, ask.view("pointer", &Pointer { id: p.id.clone(), name: p.name.clone(), tint: p.tint.to_string(), x, y })))
}
fn here(ask: &Ask, plan: &Laid, key: &str) -> View {
  let face = |(who, p): (&String, &Person)| {
    let away = who != key && plan.is_away(who);
    Face {
      id: p.id.clone(),
      name: if who == key { format!("{} (you)", p.name) } else { p.name.clone() },
      short: short(&p.name),
      tint: p.tint.to_string(),
      doing: match (plan.seat_of(who), p.at) {
        _ if away => "Away".into(),
        (Some(n), _) => format!("At table {}", n / PLACES + 1),
        (None, Some((t, ..))) => format!("Looking at table {}", t + 1),
        _ => "Standing".into(),
      },
      away,
      program: p.program,
    }
  };
  let free = plan.seats.iter().filter(|s| s.who.is_none()).count() as u32;
  ask.view("here", &Here { count: plan.people.len() as u32, free, faces: plan.people.iter().map(face).collect() })
}
const OVER: [&str; TABLES] = ["over-0", "over-1", "over-2", "over-3", "over-4", "over-5"];

fn told<'a>(room: &Room, ask: &'a Ask, what: &Told) -> Option<Patch<'a>> {
  let (key, answer) = (me(ask), ask.answer());
  Some(match what {
    Told::Here => answer.region("here", &here(ask, &room.plan(), key)),
    Told::Seat(n, by) => answer.by(by).region(&format!("seat-{n}"), &seat(ask, room, &room.plan(), *n, key)),
    Told::At { who, .. } if who == key => return None,
    Told::At { id, name, tint, table, x, y, rendered, .. } => {
      let drawn =
        rendered.get_or_init(|| ask.view("pointer", &Pointer { id: id.clone(), name: name.clone(), tint: tint.to_string(), x: *x, y: *y }));
      answer.insert(OVER[*table], At::End, drawn)
    }
    Told::Gone(id) => answer.remove(&format!("at-{id}")),
  })
}

async fn supper(State(room): S, ask: Ask) -> Response {
  let (key, made) = match me(&ask) {
    "" => (new_key(), true),
    key => (key.to_string(), false),
  };
  room.seen(&key);
  let main = {
    let plan = room.plan();
    let at = room.feed.at();
    let tables = (0..TABLES)
      .map(|t| Table {
        id: t.to_string(),
        name: format!("Table {}", t + 1),
        seats: (t * PLACES..(t + 1) * PLACES).map(|n| seat(&ask, &room, &plan, n, &key)).collect(),
        pointers: plan.people.iter().filter(|p| *p.0 != key).filter_map(|p| pointer(&ask, p.1)).filter(|p| p.0 == t).map(|p| p.1).collect(),
      })
      .collect();
    let me = plan.people.get(&key).map_or_else(|| room.person(&key).name, |p| p.name.clone());
    ask.view("plan", &Plan { at, me, here: here(&ask, &plan, &key), tables })
  };
  let title = "Supper at the boathouse";
  let about = "Shared seating plan for supper at the boathouse.";
  let url = format!("{}/supper", ask.origin());
  let document = Document { body: ask.view("outer", &Outer {}).to_string(), ..Document::titled(title) }
    .canonical(url.clone())
    .meta("description", about)
    .meta("color-scheme", "light dark")
    .meta("og:title", title)
    .meta("og:description", about)
    .meta("og:type", "website")
    .meta("og:url", url)
    .meta("twitter:card", "summary");
  let mut r = ask.page(&[("main", main)], document);
  if made {
    let secure = if ask.is_secure() { "; Secure" } else { "" };
    let set = format!("{}={key}; Path=/; HttpOnly; SameSite=Lax{secure}", cookie(&ask));
    r.headers_mut().append(header::SET_COOKIE, HeaderValue::from_str(&set).expect("a key is letters and digits"));
  }
  r
}
async fn live(State(room): S, ask: Ask) -> Response {
  let watching = Watching::new(&room, me(&ask));
  let feed = room.feed.clone();
  feed.stream(ask, move |ask, what| told(watching.room(), ask, what))
}
async fn point(State(room): S, ask: Ask, sent: Bytes) -> StatusCode {
  let n = |name: &str| field(&sent, name).parse::<u32>().ok();
  let at = n("table").zip(n("x")).zip(n("y")).map(|((t, x), y)| (t as usize, x.min(100), y.min(100)));
  room.point(me(&ask), at.filter(|a| a.0 < TABLES));
  StatusCode::NO_CONTENT
}
async fn sit(State(room): S, Path(n): Path<usize>, ask: Ask, sent: Bytes) -> Response {
  if n >= TABLES * PLACES {
    return StatusCode::NOT_FOUND.into_response();
  }
  let (key, by) = (me(&ask), ask.idempotency_key().to_string());
  let done = if field(&sent, "leave").is_empty() {
    room.sit(key, n, &by)
  } else {
    room.stand(key, n, &by);
    Ok(None)
  };
  if !ask.patch {
    return Redirect::to("/supper").into_response();
  }
  let plan = room.plan();
  let freed = done.as_ref().ok().copied().flatten();
  let answer = freed.into_iter().chain([n]).fold(ask.answer(), |a, n| a.region(&format!("seat-{n}"), &seat(&ask, &room, &plan, n, key)));
  match done {
    Ok(_) => answer.region("here", &here(&ask, &plan, key)).send(),
    Err(Refused::Held(who)) => answer.toast(&format!("{who} sat there first.")).refused().send(),
    Err(Refused::Full) => answer.toast("The room is full. You can still watch.").refused().send(),
  }
}

pub fn routes(_: Surface) -> Router {
  let room = Arc::new(Room::new());
  tokio::spawn(sweeping(room.clone()));
  if std::env::var_os("SURFACE_TEST").is_none() {
    tokio::spawn(programs(room.clone()));
  }
  Router::new()
    .route("/supper", get(supper))
    .route("/supper/live", get(live))
    .route("/supper/at", post(point))
    .route("/supper/seats/{n}", post(sit))
    .with_state(room)
}
