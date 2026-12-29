use super::{Format, Now, Surface, cookie, guard::safe, plan, said};
use crate::{
  ViewModel,
  changes::topic,
  reads::{Mine, Own, Reading, clock, titled},
};
use axum::{
  extract::{FromRequestParts, Request},
  http::{HeaderMap, StatusCode, Uri, header, request::Parts},
  response::{IntoResponse, Response},
};
use std::{
  borrow::Cow,
  collections::{HashMap, HashSet},
  fmt::Display,
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
  },
  time::Duration,
};
use surface_view::{
  Data, Moment, View,
  kept::{self, Kept},
  reader::Reader,
};

pub(crate) struct AskState {
  pub(crate) own: Own,
  pub(crate) sent: Mutex<Vec<(String, String)>>,
  pub(crate) receipts: Mutex<HashMap<String, String>>,
  pub(crate) mine: Mutex<Option<Arc<Mine>>>,
  pub(super) wrote: AtomicBool,
}

#[derive(Clone)]
pub struct Ask {
  pub surface: Surface,
  pub headers: Arc<HeaderMap>,
  pub reader: Reader,
  pub patch: bool,
  pub ahead: bool,
  pub(super) format: Format,
  pub(super) path: Arc<str>,
  pub(super) get: bool,
  pub(super) now: Arc<Now>,
  pub(crate) who: Option<Arc<str>>,
  pub(crate) state: Arc<AskState>,
  pub(crate) only: Option<Arc<HashSet<String>>>,
}

impl<S: Send + Sync> FromRequestParts<S> for Ask {
  type Rejection = (StatusCode, &'static str);
  async fn from_request_parts(p: &mut Parts, _: &S) -> Result<Ask, Self::Rejection> {
    p.extensions.get().cloned().ok_or((StatusCode::INTERNAL_SERVER_ERROR, BARE))
  }
}
pub(super) const BARE: &str = "this address is outside surface.around()";

type Answer = Box<dyn FnOnce(&Ask) -> Response + Send>;
#[derive(Clone)]
struct Later(Arc<Mutex<Option<Answer>>>);
pub fn defer(answer: impl FnOnce(&Ask) -> Response + Send + 'static) -> Response {
  let mut r = (StatusCode::INTERNAL_SERVER_ERROR, BARE).into_response();
  r.extensions_mut().insert(Later(Arc::new(Mutex::new(Some(Box::new(answer))))));
  r
}

pub(super) fn settled(mut a: Response, ask: &Ask) -> Response {
  while let Some(Later(l)) = a.extensions_mut().remove() {
    if let Some(answer) = l.lock().unwrap().take() {
      a = answer(ask)
    }
  }
  a
}

impl Ask {
  pub(super) fn new(surface: Surface, r: &Request, format: Format) -> Ask {
    let c = &surface.0.config.reader;
    let now = Reader::now();
    let zone = if c.follow { cookie(r.headers(), "surface-zone") } else { "" };
    let reader = if zone.is_empty() {
      surface.0.reader.later(now)
    } else if zone.contains("%2F") || zone.contains("%2f") {
      let decoded = zone.replace("%2F", "/").replace("%2f", "/");
      Reader::new(&c.language, &c.zone, Some(&decoded), now)
    } else {
      Reader::new(&c.language, &c.zone, Some(zone), now)
    };
    let mine = Mine::read(cookie(r.headers(), &surface.0.mine_cookie)).map(Arc::new);
    Ask {
      reader,
      patch: format == Format::Patch,
      format,
      path: Arc::from(r.uri().path_and_query().map_or("/", |x| x.as_str())),
      ahead: r.headers().contains_key("surface-ahead"),
      get: safe(r.method()),
      headers: Arc::new(r.headers().clone()),
      now: surface.now(),
      who: None,
      state: Arc::new(AskState {
        own: Own::default(),
        sent: Mutex::default(),
        receipts: Mutex::default(),
        mine: Mutex::new(mine),
        wrote: AtomicBool::new(false),
      }),
      only: None,
      surface,
    }
  }
  pub(crate) fn elsewhere(&self, address: &str) -> Ask {
    Ask {
      path: Arc::from(address),
      get: true,
      patch: true,
      format: Format::Patch,
      ahead: false,
      state: Arc::new(AskState {
        own: self.state.own.anew(),
        sent: Mutex::default(),
        receipts: Mutex::default(),
        mine: Mutex::new(self.mine()),
        wrote: AtomicBool::new(false),
      }),
      only: None,
      now: self.surface.now(),
      reader: self.reader.later(Reader::now()),
      ..self.clone()
    }
  }
  pub fn as_user(mut self, who: impl Into<Arc<str>>) -> Ask {
    self.who = Some(who.into());
    self
  }
  pub fn read(&self, name: impl Display) -> Reading<'_> {
    Reading::new(self.surface.reads(), &self.state.own, self.who.as_deref(), self.mine(), name.to_string())
  }
  pub(crate) fn mine(&self) -> Option<Arc<Mine>> {
    self.state.mine.lock().unwrap().clone()
  }
  pub fn until(&self, when: Moment) {
    self.state.own.until(when)
  }
  pub fn titled(&self, title: &str) {
    titled(title)
  }
  pub async fn changed(&self, topics: impl IntoIterator<Item = impl Display>) {
    let names: Vec<String> = topics.into_iter().map(|t| t.to_string()).collect();
    if names.is_empty() {
      return;
    }
    let hashed: Vec<u64> = names.iter().map(topic).collect();
    self.state.own.forget();
    let p = self.surface.tell(&names).await;
    let mut m = self.state.mine.lock().unwrap();
    let had = m.take().filter(|m| m.when.saturating_add(REMEMBERED.as_millis() as u64) > clock());
    let mut now = Mine { order: p.order, at: p.at, when: clock(), topics: hashed.into_iter().collect(), all: false };
    if let Some(had) = had {
      now.all = had.all;
      now.topics.extend(&had.topics);
      if had.order == now.order {
        now.at = now.at.max(had.at)
      }
    }
    *m = Some(Arc::new(now));
    self.state.wrote.store(true, Ordering::Relaxed);
  }
  pub fn address(&self) -> &str {
    &self.path
  }
  pub fn origin(&self) -> String {
    self.surface.origin(&self.headers)
  }
  pub fn is_safe(&self) -> bool {
    self.get
  }
  pub fn is_secure(&self) -> bool {
    self.surface.0.news.is_none() && self.surface.public(&self.headers)
  }
  pub fn in_timezone(mut self, zone: &str) -> Ask {
    self.reader = self.reader.at_place(zone, false);
    self
  }
  pub fn query(&self, n: &str) -> Cow<'_, str> {
    let q = self.path.split_once('?').map_or("", |x| x.1);
    form_urlencoded::parse(q.as_bytes()).find(|(k, _)| k == n).map_or(Cow::Borrowed(""), |(_, v)| v)
  }
  pub fn query_all(&self, n: &str) -> Vec<String> {
    let q = self.path.split_once('?').map_or("", |x| x.1);
    form_urlencoded::parse(q.as_bytes()).filter(|(k, _)| k == n).map(|(_, v)| v.into_owned()).collect()
  }
  pub fn build(&self) -> &str {
    &self.now.release.id
  }
  pub fn cookie(&self, n: &str) -> &str {
    cookie(&self.headers, n)
  }
  pub fn idempotency_key(&self) -> &str {
    said(&self.headers, "idempotency-key")
  }
  pub fn view<T: Data + ?Sized>(&self, name: &str, model: &T) -> View {
    self.now.view(name, model, &self.reader)
  }
  pub fn views<T: Data>(&self, name: &str, items: impl IntoIterator<Item = T>) -> View {
    self.now.views(name, items, &self.reader)
  }
  pub(crate) fn kept_from<T: ViewModel>(&self, model: &T) -> Kept {
    kept::keep(plan(&self.now.plans, T::VIEW), model, &self.reader, u64::MAX).expect("nothing limits this")
  }
  pub fn draw<T: ViewModel>(&self, model: &T) -> View {
    self.view(T::VIEW, model)
  }
  pub(crate) fn holds(&self, id: &str) -> Option<&str> {
    said(&self.headers, "surface-holds").split(',').find_map(|h| h.strip_prefix(id)?.strip_prefix('='))
  }
  pub fn came_from(&self) -> Option<Uri> {
    said(&self.headers, header::REFERER).parse().ok()
  }
}

pub(super) const REMEMBERED: Duration = Duration::from_secs(60);
