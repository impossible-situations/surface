use crate::{
  goods::{FINISHES, Item, LAMPS, SIZES},
  models::*,
  sessions::{PEOPLE, Person, Placed, Session, Sessions},
};
use axum::{
  Router,
  body::Bytes,
  extract::{Path, State},
  http::{HeaderValue, StatusCode, header},
  response::{IntoResponse, Redirect, Response},
  routing::{get, post},
};
use std::sync::{
  Arc,
  atomic::{AtomicU32, Ordering},
};
use surface::{
  Ask, Document, Patch, Surface,
  view::{Money, View, reader::Reader},
};

struct Shop {
  sessions: Sessions,
  orders: AtomicU32,
}
type S = State<Arc<Shop>>;

fn field(sent: &[u8], name: &str) -> String {
  form_urlencoded::parse(sent).find(|x| x.0 == name).map(|x| x.1.into_owned()).unwrap_or_default()
}
fn aud(minor: i64) -> Money {
  Money::new(minor, "AUD")
}

fn page(ask: &Ask, main: View, path: &str, kind: &str, about: &str, d: Document) -> Response {
  let title = format!("{} · Lantern Street", d.title);
  let url = (!path.is_empty()).then(|| format!("{}{path}", ask.origin()));
  let mut d = Document { title: title.clone(), body: ask.view("outer", &Outer {}).to_string(), ..d }
    .meta("description", about)
    .meta("color-scheme", "light dark")
    .meta("og:title", title)
    .meta("og:description", about)
    .meta("og:type", kind)
    .meta("twitter:card", "summary");
  if let Some(url) = url {
    d = d.canonical(url.clone()).meta("og:url", url);
  }
  ask.page(&[("top", ask.view("top", &Top {})), ("main", main)], d)
}
fn missing(ask: &Ask) -> Response {
  let mut r = page(ask, ask.view("missing", &Missing {}), "", "website", "That lamp is not on the shelf.", Document::titled("Not found"));
  *r.status_mut() = StatusCode::NOT_FOUND;
  r
}

fn card(lamp: usize) -> Card {
  let item = Item { lamp, finish: lamp % FINISHES.len(), size: 0 };
  Card {
    href: item.href(),
    name: item.of().name.into(),
    shape: item.of().shape,
    finish: FINISHES[item.finish].0,
    from: aud(item.of().price),
  }
}
fn product(item: Item) -> Product {
  let lamp = item.of();
  let pick = |to: Item, label: &str| Pick { href: to.href(), label: label.into(), finish: FINISHES[to.finish].0, on: to == item };
  Product {
    id: item.key(),
    name: lamp.name.into(),
    about: lamp.about.into(),
    shape: lamp.shape,
    finish: FINISHES[item.finish].0,
    price: aud(item.price()),
    stock: item.stock(),
    finishes: FINISHES.iter().enumerate().map(|(finish, f)| pick(Item { finish, ..item }, f.2)).collect(),
    sizes: SIZES.iter().enumerate().map(|(size, s)| pick(Item { size, ..item }, s.1)).collect(),
    facts: lamp.facts.iter().map(|f| Fact { name: f.0.into(), value: f.1.into() }).collect(),
    yours: format!("/shop/yours/price?of={}", item.key()),
    others: (0..LAMPS.len()).filter(|l| *l != item.lamp).map(card).collect(),
  }
}

fn yours(ask: &Ask, s: &Session) -> View {
  ask.view("yours", &Yours { who: s.person.map_or(String::new(), |p| p.name.into()), count: s.count() })
}
fn your_price(ask: &Ask, s: &Session, item: Item) -> View {
  ask.view("your-price", &YourPrice { price: aud(s.price(item.price())), trade: s.off() > 0 })
}
fn bag(ask: &Ask, s: &Session, id: &str, refusal: &str) -> View {
  let (full, total) = (s.full(), s.total());
  let lines = s
    .bag
    .iter()
    .map(|(item, many)| Line {
      key: item.key(),
      name: item.of().name.into(),
      detail: format!("{}, {}", FINISHES[item.finish].2, SIZES[item.size].1.to_lowercase()),
      href: item.href(),
      shape: item.of().shape,
      finish: FINISHES[item.finish].0,
      many: *many,
      sum: aud(s.price(item.price()) * *many as i64),
    })
    .collect();
  ask.view("bag", &Bag { id: id.into(), lines, refusal: refusal.into(), trade: total < full, off: aud(full - total), total: aud(total) })
}
fn account(ask: &Ask, s: &Session, id: &str, why: &str, then: &str) -> View {
  let person = |p: &Person| Persona { id: p.id.into(), name: p.name.into(), about: p.about.into() };
  let order = |o: &Placed| Order { number: o.number.to_string(), at: o.at, count: o.count, total: aud(o.total) };
  ask.view(
    "account",
    &Account {
      id: id.into(),
      why: why.into(),
      then: then.into(),
      name: s.person.map_or(String::new(), |p| p.name.into()),
      about: s.person.map_or(String::new(), |p| p.about.into()),
      orders: s.orders.iter().rev().map(order).collect(),
      people: if s.person.is_none() { PEOPLE.iter().map(person).collect() } else { vec![] },
    },
  )
}

fn shell<'a>(ask: &'a Ask, s: &Session, refusal: &str) -> Patch<'a> {
  ask
    .answer()
    .region("yours", &yours(ask, s))
    .region("bag", &bag(ask, s, "bag", refusal))
    .region("account", &account(ask, s, "account", "", ""))
}
fn with_bag<'a>(ask: &'a Ask, s: &Session, refusal: &str) -> Patch<'a> {
  let answer = shell(ask, s, refusal);
  if ask.came_from().is_some_and(|u| u.path() == "/shop/bag") {
    answer.region("bag-here", &bag(ask, s, "bag-here", refusal))
  } else {
    answer
  }
}
fn with_page<'a>(ask: &'a Ask, s: &Session) -> Patch<'a> {
  let answer = shell(ask, s, "");
  match ask.came_from().as_ref().map(|u| u.path()) {
    Some("/shop/bag") => answer.region("bag-here", &bag(ask, s, "bag-here", "")),
    Some("/shop/account") => answer.region("account-here", &account(ask, s, "account-here", "", "")),
    _ => answer,
  }
}
fn with_price<'a>(answer: Patch<'a>, ask: &'a Ask, s: &Session) -> Patch<'a> {
  let Some(from) = ask.came_from() else { return answer };
  let Some(item) = from.path().strip_prefix("/shop/").and_then(|lamp| shown(lamp, from.query().unwrap_or(""))) else { return answer };
  answer.region("your-price", &your_price(ask, s, item))
}
fn shown(lamp: &str, query: &str) -> Option<Item> {
  Item::named(lamp, &field(query.as_bytes(), "finish"), &field(query.as_bytes(), "size"))
}
fn keeping(cookie: Option<HeaderValue>, mut r: Response) -> Response {
  if let Some(c) = cookie {
    r.headers_mut().append(header::SET_COOKIE, c);
  }
  r
}

async fn shelf(ask: Ask) -> Response {
  let main = ask.view("shelf", &Shelf { lamps: (0..LAMPS.len()).map(card).collect() });
  page(&ask, main, "/shop", "website", "Three lamps, each in three finishes and two sizes.", Document::titled("Lamps").shared())
}
async fn lamp(Path(id): Path<String>, ask: Ask) -> Response {
  let Some(item) = Item::named(&id, &ask.query("finish"), &ask.query("size")) else { return missing(&ask) };
  let shown = product(item);
  if ask.wants_markdown() {
    return ask.markdown_shared(ask.surface.text("product", &shown, &ask.surface.anyone()));
  }
  let about = serde_json::json!({
      "@context": "https://schema.org", "@type": "Product", "name": shown.name, "description": shown.about, "sku": shown.id,
      "offers": { "@type": "Offer", "priceCurrency": shown.price.currency, "price": format!("{}.{:02}", item.price() / 100, item.price() % 100),
          "availability": if item.left() > 0 { "https://schema.org/InStock" } else { "https://schema.org/OutOfStock" } },
  });
  page(
    &ask,
    ask.view("product", &shown),
    &format!("/shop/{}", item.of().id),
    "product",
    &shown.about,
    Document::titled(&shown.name).shared().about(about),
  )
}

async fn all_yours(State(shop): S, ask: Ask) -> Response {
  if ask.patch { shell(&ask, &shop.sessions.of(&ask), "").send() } else { Redirect::to("/shop/account").into_response() }
}
async fn price(State(shop): S, ask: Ask) -> Response {
  let Some(item) = Item::from_key(&ask.query("of")) else { return StatusCode::NOT_FOUND.into_response() };
  if !ask.patch {
    return Redirect::to(&item.href()).into_response();
  }
  ask.answer().region("your-price", &your_price(&ask, &shop.sessions.of(&ask), item)).send()
}

async fn see_bag(State(shop): S, ask: Ask) -> Response {
  let body = bag(&ask, &shop.sessions.of(&ask), "bag-here", "");
  page(
    &ask,
    ask.view("alone", &Alone { key: "bag".into(), title: "Your bag".into(), body }),
    "/shop/bag",
    "website",
    "Items in your Lantern Street bag.",
    Document::titled("Your bag"),
  )
}
async fn add(State(shop): S, ask: Ask, sent: Bytes) -> Response {
  let Some(item) = Item::from_key(&field(&sent, "item")) else { return StatusCode::BAD_REQUEST.into_response() };
  let many = field(&sent, "many").parse::<u32>().unwrap_or(1).clamp(1, 99);
  let mut fits = true;
  let (s, cookie) = shop.sessions.change(&ask, |s| {
    if s.is_new(ask.idempotency_key()) {
      let had = s.bag.iter().find(|l| l.0 == item).map_or(0, |l| l.1);
      fits = s.put(item, had + many);
    }
  });
  let refusal = if fits { String::new() } else { few(item) };
  let answer = if ask.patch { with_bag(&ask, &s, &refusal).open("bag-drawer").send() } else { Redirect::to("/shop/bag").into_response() };
  keeping(cookie, answer)
}
fn few(item: Item) -> String {
  let left = item.left();
  let name = item.of().name.to_lowercase();
  if left == 0 {
    format!("The {name} is sold out in that finish and size.")
  } else {
    format!("There are {left} of that {name} left, so that is what is in your bag.")
  }
}
async fn set_lines(State(shop): S, ask: Ask, sent: Bytes) -> Response {
  let mut refusal = String::new();
  let (s, cookie) = shop.sessions.change(&ask, |s| {
    let gone = field(&sent, "remove");
    for (item, had) in s.bag.clone() {
      let want = if gone == item.key() { 0 } else { field(&sent, &item.key()).parse().unwrap_or(had) };
      if !s.put(item, want) {
        refusal = few(item)
      }
    }
  });
  let answer = if ask.patch { with_bag(&ask, &s, &refusal).send() } else { Redirect::to("/shop/bag").into_response() };
  keeping(cookie, answer)
}
async fn order(State(shop): S, ask: Ask) -> Response {
  let before = shop.sessions.of(&ask);
  if before.person.is_none() {
    if !ask.patch {
      return Redirect::to("/shop/account?then=bag").into_response();
    }
    let why = account(&ask, &before, "account", WHY, "bag");
    return ask.answer().region("account", &why).open("account-drawer").send();
  }
  let mut placed = None;
  let (s, _) = shop.sessions.change(&ask, |s| {
    if s.bag.is_empty() {
      return;
    }
    let total = s.total();
    let number = shop.orders.fetch_add(1, Ordering::Relaxed);
    s.orders.push(Placed { number, at: Reader::now(), count: s.count(), total });
    s.bag.clear();
    placed = Some(number);
  });
  match placed {
    _ if !ask.patch => Redirect::to("/shop/account").into_response(),
    Some(n) => with_page(&ask, &s).toast(&format!("Order {n} is placed")).send(),
    None => with_page(&ask, &s).send(),
  }
}
const WHY: &str = "Sign in to place your order. Your bag comes with you.";

async fn see_account(State(shop): S, ask: Ask) -> Response {
  let then = ask.query("then") == "bag";
  let body = account(&ask, &shop.sessions.of(&ask), "account-here", if then { WHY } else { "" }, if then { "bag" } else { "" });
  page(
    &ask,
    ask.view("alone", &Alone { key: "account".into(), title: "Your account".into(), body }),
    "/shop/account",
    "website",
    "Sign in and review your Lantern Street orders.",
    Document::titled("Your account"),
  )
}
async fn sign_in(State(shop): S, ask: Ask, sent: Bytes) -> Response {
  let who = field(&sent, "person");
  let any = shop.orders.load(Ordering::Relaxed) as usize + ask.reader.now.0 as usize;
  let person = PEOPLE.iter().find(|p| p.id == who).unwrap_or(&PEOPLE[any % PEOPLE.len()]);
  let (s, cookie) = shop.sessions.sign_in(&ask, person);
  let bag_next = field(&sent, "then") == "bag";
  let answer = if ask.patch {
    let answer = with_price(with_page(&ask, &s), &ask, &s).toast(&format!("Signed in as {}", person.name));
    if bag_next { answer.open("bag-drawer").send() } else { answer.send() }
  } else {
    Redirect::to(if bag_next { "/shop/bag" } else { "/shop/account" }).into_response()
  };
  keeping(Some(cookie), answer)
}
async fn sign_out(State(shop): S, ask: Ask) -> Response {
  let cookie = shop.sessions.sign_out(&ask);
  let empty = Session::default();
  let answer = if ask.patch {
    with_price(with_page(&ask, &empty), &ask, &empty).toast("Signed out").send()
  } else {
    Redirect::to("/shop").into_response()
  };
  keeping(Some(cookie), answer)
}

pub fn routes(_: Surface) -> Router {
  Router::new()
    .route("/shop", get(shelf))
    .route("/shop/yours", get(all_yours))
    .route("/shop/yours/price", get(price))
    .route("/shop/bag", get(see_bag).post(add))
    .route("/shop/bag/lines", post(set_lines))
    .route("/shop/order", post(order))
    .route("/shop/account", get(see_account))
    .route("/shop/session", post(sign_in))
    .route("/shop/session/end", post(sign_out))
    .route("/shop/{lamp}", get(lamp))
    .with_state(Arc::new(Shop { sessions: Sessions::default(), orders: AtomicU32::new(1001) }))
}
