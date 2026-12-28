use crate::{
  changes::{Cursor, hash},
  held::Drawn,
  http::{Ask, Document, print},
  reads::{Used, anew, clock, noted, push_code},
};
use axum::{http::StatusCode, response::Response};
use futures_util::future::try_join_all;
use std::{
  collections::{BTreeSet, HashMap},
  future::Future,
  hash::Hash,
  pin::Pin,
  sync::{Arc, Mutex, atomic::Ordering::Relaxed},
  time::Duration,
};
use surface_view::View;

type Make<'a, E> = Box<dyn Fn() -> Pin<Box<dyn Future<Output = Result<View, E>> + Send + 'a>> + Send + Sync + 'a>;
struct Part<'a, E> {
  id: &'static str,
  seq: usize,
  inputs: u64,
  shared_inputs: u64,
  shared: bool,
  main: bool,
  within: Option<usize>,
  make: Make<'a, E>,
}
struct Frame<'a> {
  id: &'static str,
  seq: usize,
  inputs: u64,
  make: Box<dyn Fn(&Pieces) -> View + Send + Sync + 'a>,
}

pub struct Pieces(HashMap<&'static str, Arc<Drawn<'static>>>);
impl Pieces {
  pub fn of(&self, id: &str) -> View {
    self.0.get(id).map_or_else(View::default, |d| View::kept(&d.html))
  }
}

pub struct Show<'a, E> {
  ask: &'a Ask,
  document: Document,
  parts: Vec<Part<'a, E>>,
  frames: Vec<Frame<'a>>,
  refused: bool,
}

pub(crate) struct Receipt {
  inputs: u64,
  since: Cursor,
  pub used: Used,
}
const RECEIPT_HOLDS: usize = 48;
impl Receipt {
  pub(crate) fn read(held: &str) -> Option<Receipt> {
    let mut p = held.split('~');
    p.next()?;
    let mut n = || u64::from_str_radix(p.next()?, 36).ok();
    let (inputs, order, at, until, heard) = (n()?, n()?, n()?, n()?, n()?);
    drop(n);
    let rest = p.next()?;
    if p.next().is_some() {
      return None;
    }
    let topics = rest.split('.').filter(|t| !t.is_empty()).map(|t| u64::from_str_radix(t, 36).ok()).collect::<Option<_>>()?;
    Some(Receipt {
      inputs,
      since: Cursor { order, at },
      used: Used {
        until: match until {
          0 => None,
          u => Some(u),
        },
        heard: heard > 0,
        topics,
        ..Default::default()
      },
    })
  }
  fn text(&self) -> String {
    if self.used.loose || self.used.topics.len() > RECEIPT_HOLDS {
      return String::new();
    }
    let mut out = String::with_capacity(64 + self.used.topics.len() * 14);
    out.push('~');
    push_code(&mut out, self.inputs);
    out.push('~');
    push_code(&mut out, self.since.order);
    out.push('~');
    push_code(&mut out, self.since.at);
    out.push('~');
    push_code(&mut out, self.used.until.unwrap_or(0));
    out.push('~');
    out.push(if self.used.heard { '1' } else { '0' });
    out.push('~');
    for (i, t) in self.used.topics.iter().enumerate() {
      if i > 0 {
        out.push('.');
      }
      push_code(&mut out, *t);
    }
    out
  }
  pub(crate) fn stands(&self, ask: &Ask) -> bool {
    ask.surface.reads().stands(&self.used, self.since, None, ask.mine().as_deref())
  }
}

struct SharedPart(Arc<Drawn<'static>>, Used);
enum Made {
  Left,
  View(Arc<Drawn<'static>>, Receipt),
}

impl Ask {
  pub fn show<E>(&self, document: Document) -> Show<'_, E> {
    Show { ask: self, document, parts: vec![], frames: vec![], refused: false }
  }
}
impl<'a, E: Send + 'a> Show<'a, E> {
  pub fn part<F: Future<Output = Result<View, E>> + Send + 'a>(
    mut self,
    id: &'static str,
    make: impl Fn() -> F + Send + Sync + 'a,
  ) -> Self {
    let at = self.ask.address();
    self = self.part_of(id, at, make);
    if let Some(p) = self.parts.last_mut() {
      p.main = true
    }
    self
  }
  pub fn part_of<F: Future<Output = Result<View, E>> + Send + 'a>(
    mut self,
    id: &'static str,
    inputs: impl Hash,
    make: impl Fn() -> F + Send + Sync + 'a,
  ) -> Self {
    let a = self.ask;
    let seq = self.parts.len() + self.frames.len();
    let shared_inputs = hash((id, &inputs, a.build(), &a.reader.language, &a.reader.zone_name));
    let inputs = hash((shared_inputs, &a.who));
    self.parts.push(Part {
      id,
      seq,
      inputs,
      shared_inputs,
      shared: false,
      main: false,
      within: self.frames.len().checked_sub(1),
      make: Box::new(move || Box::pin(make())),
    });
    self
  }
  pub fn frame(mut self, id: &'static str, inputs: impl Hash, make: impl Fn(&Pieces) -> View + Send + Sync + 'a) -> Self {
    let a = self.ask;
    let seq = self.parts.len() + self.frames.len();
    self.frames.push(Frame {
      id,
      seq,
      inputs: hash(("frame", id, inputs, a.build(), &a.who, &a.reader.language, &a.reader.zone_name)),
      make: Box::new(make),
    });
    self
  }
  pub fn shared(mut self) -> Self {
    if let Some(p) = self.parts.last_mut() {
      p.shared = true;
      p.inputs = p.shared_inputs;
    }
    self
  }
  pub fn live(mut self) -> Self {
    self.document.live = true;
    self
  }
  pub fn refused(mut self) -> Self {
    self.refused = true;
    self
  }

  pub async fn send(self) -> Result<Response, E> {
    let Show { ask, mut document, parts, frames, refused } = self;
    if refused {
      document.shared = false;
    }
    let stands: Vec<bool> = frames
      .iter()
      .map(|f| {
        ask.only.is_some() || ask.patch && !document.shared && ask.holds(f.id).and_then(Receipt::read).is_some_and(|r| r.inputs == f.inputs)
      })
      .collect();
    let made = try_join_all(parts.iter().map(|p| p.run(ask, document.shared || p.within.is_some_and(|f| !stands[f])))).await?;
    let apart = ask.state.own.apart();
    let (mut left, mut named, mut regions, mut since) = (stands.contains(&true), false, vec![], HashMap::new());
    for (p, m) in parts.iter().zip(made) {
      let Made::View(v, mut r) = m else {
        left = true;
        continue;
      };
      named |= p.main;
      since.insert(p.id, r.since);
      r.used.add(&apart);
      if let Some(t) = &r.used.title {
        document.title.clone_from(t);
        named = true
      }
      if !document.shared && !(p.main && !ask.is_safe()) {
        ask.state.receipts.lock().unwrap().insert(p.id.into(), r.text());
      }
      regions.push((p.seq, p.id, v));
    }
    if ask.surface.proofs().is_some() && !document.shared && ask.is_safe() {
      let snap: Vec<_> = regions.iter().map(|(_, id, v)| (*id, v.clone())).collect();
      prove(ask, &parts, &snap, &since).await
    }
    let mut out: Vec<(&str, Arc<Drawn<'_>>, String)> = vec![];
    for (n, f) in frames.iter().enumerate().rev().filter(|f| !stands[f.0]) {
      let inside: Vec<_> =
        regions.iter().filter(|r| parts.iter().any(|p| p.id == r.1 && p.within == Some(n))).map(|r| (r.1, r.2.clone())).collect();
      regions.retain(|r| !inside.iter().any(|i| i.0 == r.1));
      let holds = if document.shared {
        String::new()
      } else {
        inside.iter().filter_map(|(id, v)| Some(format!("{id}={}", ask.fingerprint(id, v, None)?.0))).collect::<Vec<_>>().join(",")
      };
      let v = Arc::new(Drawn::new(String::from((f.make)(&Pieces(inside.into_iter().collect())))));
      if !document.shared {
        ask
          .state
          .receipts
          .lock()
          .unwrap()
          .insert(f.id.into(), Receipt { inputs: f.inputs, since: ask.surface.reads().changes.cursor(), used: Used::default() }.text());
      }
      named = true;
      let at = regions.iter().position(|r| r.0 > f.seq).unwrap_or(regions.len());
      out.push((f.id, v, holds));
      regions.insert(at, (f.seq, f.id, out.last().expect("just put there").1.clone()));
    }
    let mut r = if ask.patch {
      let mut a = ask.answer().of(document.kind).shared(document.shared);
      if named {
        a = a.title(&document.title)
      }
      for (_, id, v) in &regions {
        a = a.part(id, v, out.iter().find(|o| o.0 == *id).map_or("", |o| &o.2))
      }
      if left {
        a = a.partly()
      }
      if document.live && !document.shared && ask.is_safe() && !regions.is_empty() {
        a = a.follows()
      }
      a.send()
    } else {
      ask.whole(
        regions.iter().map(|(_, id, v)| (*id, &**v)),
        &out.iter().map(|o| &*o.2).filter(|h| !h.is_empty()).collect::<Vec<_>>().join(","),
        document,
      )
    };
    if refused {
      *r.status_mut() = StatusCode::UNPROCESSABLE_ENTITY
    }
    Ok(r)
  }
}

impl<'a, E: Send + 'a> Part<'a, E> {
  async fn run(&self, ask: &Ask, whole: bool) -> Result<Made, E> {
    let reads = ask.surface.reads();
    let fixed = !(self.main && !ask.is_safe());
    if ask.only.as_ref().is_some_and(|o| !o.contains(self.id)) {
      return Ok(Made::Left);
    }
    if ask.patch
      && !whole
      && fixed
      && let Some(r) = ask.holds(self.id).and_then(Receipt::read)
      && r.inputs == self.inputs
      && r.stands(ask)
    {
      reads.counts.left.fetch_add(1, Relaxed);
      ask.state.own.tally.left.fetch_add(1, Relaxed);
      return Ok(Made::Left);
    }
    let key = reads.key(("part", self.inputs));
    let mut _turn = None;
    if self.shared && fixed {
      let kept = || {
        let (k, _, since) = reads.made::<SharedPart>(key, ask.mine().as_deref())?;
        Some(Made::View(k.0.clone(), Receipt { inputs: self.inputs, since, used: k.1.clone() }))
      };
      if let Some(made) = kept() {
        return Ok(made);
      }
      _turn = reads.turn(key).await;
      if let Some(made) = kept() {
        return Ok(made);
      }
    }
    let since = reads.changes.cursor();
    let (v, used) = noted((self.make)()).await;
    reads.counts.drawn.fetch_add(1, Relaxed);
    ask.state.own.tally.drawn.fetch_add(1, Relaxed);
    let v = Arc::new(Drawn::new(String::from(v?)));
    if self.shared && fixed {
      if used.personal {
        if cfg!(debug_assertions) || cfg!(feature = "tools") {
          personal(self.id, &used.names);
        }
      } else if !used.loose && (!used.topics.is_empty() || used.until.is_some()) {
        let told = Used { until: Some(used.until.unwrap_or(u64::MAX).min(clock() + 60_000)), ..used.clone() };
        reads.store(key, Arc::new(SharedPart(v.clone(), used.clone())), told, since, v.html.len());
      }
    }
    Ok(Made::View(v, Receipt { inputs: self.inputs, since, used }))
  }
}

fn personal(id: &'static str, names: &[String]) {
  static SAID: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
  if SAID.lock().unwrap().insert(id) {
    eprintln!("part {id} is marked shared, but it read something for one person ({}), so it is drawn for each.", names.join(", "))
  }
}

async fn prove<'a, E: Send + 'a>(
  ask: &Ask,
  parts: &[Part<'a, E>],
  sent: &[(&'static str, Arc<Drawn<'static>>)],
  since: &HashMap<&str, Cursor>,
) {
  let Some(proofs) = ask.surface.proofs() else { return };
  for p in parts.iter().filter(|p| ask.only.as_ref().is_none_or(|o| o.contains(p.id))) {
    let drawn = sent.iter().find(|s| s.0 == p.id);
    let shown = match drawn {
      Some(s) => {
        let html = plain(&s.1.html);
        if let Some(is) = ask.peek_fingerprint(p.id, &s.1) {
          proofs.lock().unwrap().insert(print(&is).into(), html.clone());
        }
        html
      }
      None => match ask.holds(p.id).and_then(|h| proofs.lock().unwrap().get(print(h)).cloned()) {
        Some(h) => h,
        None => continue,
      },
    };
    let Some(before) = since.get(p.id).copied().or_else(|| Some(Receipt::read(ask.holds(p.id)?)?.since)) else { continue };
    let (Ok(now), used) = noted(anew((p.make)())).await else { continue };
    if plain(now.as_str()) == shown {
      continue;
    }
    let changes = &ask.surface.reads().changes;
    if !changes.all_told(Duration::from_secs(5)).await {
      eprintln!("{} on {} could not be proved, because the changes behind it were not heard in time.", p.id, ask.address());
      continue;
    }
    if !changes.untouched(used.topics.iter().copied(), before) {
      continue;
    }
    eprintln!(
      "STALE {} on {} was {}, and is wrong. It read {}. Whatever changed did not say so.",
      p.id,
      ask.address(),
      if drawn.is_some() { "drawn from reads that were kept" } else { "left as it was" },
      used.names.join(", ")
    );
  }
}
fn plain(html: &str) -> String {
  let mut pieces = html.split("<time");
  pieces.next().into_iter().map(String::from).chain(pieces.map(|p| p.split_once("</time>").map_or(p, |x| x.1).to_string())).collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::{Changes, Settings, http::tests::surface_with};
  use axum::{Router, body::Body, extract::Request, routing::get};
  use std::sync::atomic::AtomicU32;
  use tower::ServiceExt;

  #[test]
  fn receipts_reject_extra_or_missing_segments() {
    let valid = Receipt { inputs: 7, since: Cursor { order: 1, at: 2 }, used: Used { until: Some(9), heard: true, ..Default::default() } };
    let text = format!("deadbeef{}", valid.text());
    assert!(Receipt::read(&text).is_some());
    assert!(Receipt::read(&format!("{text}~extra")).is_none());
    assert!(Receipt::read("deadbeef~1~2~3~4~0").is_none());
  }

  #[tokio::test]
  async fn shared_parts_cache_only_when_topics_or_expiry_are_declared() {
    let s = surface_with(Settings::new(".").changes(Changes::alone()));
    let untracked = Arc::new(AtomicU32::new(0));
    let tracked = Arc::new(AtomicU32::new(0));
    let (u, t) = (untracked.clone(), tracked.clone());
    let app = s.around(
      Router::new()
        .route(
          "/untracked",
          get(move |ask: Ask| {
            let u = u.clone();
            async move {
              ask
                .show::<std::convert::Infallible>(Document::titled("U"))
                .part("p", || {
                  let u = u.clone();
                  async move { Ok(View::kept(&format!("<p>{}</p>", u.fetch_add(1, Relaxed)))) }
                })
                .shared()
                .send()
                .await
                .unwrap()
            }
          }),
        )
        .route(
          "/tracked",
          get(move |ask: Ask| {
            let t = t.clone();
            async move {
              ask
                .show::<std::convert::Infallible>(Document::titled("T"))
                .part("p", || {
                  let (ask, t) = (ask.clone(), t.clone());
                  async move {
                    let n = ask
                      .read("k")
                      .told("items")
                      .shared()
                      .get(|| async { Ok::<_, std::convert::Infallible>(t.fetch_add(1, Relaxed)) })
                      .await?;
                    Ok(View::kept(&format!("<p>{n}</p>")))
                  }
                })
                .shared()
                .send()
                .await
                .unwrap()
            }
          }),
        ),
    );
    for _ in 0..2 {
      app.clone().oneshot(Request::builder().uri("/untracked?_format=patch").body(Body::empty()).unwrap()).await.unwrap();
      app.clone().oneshot(Request::builder().uri("/tracked?_format=patch").body(Body::empty()).unwrap()).await.unwrap();
    }
    assert_eq!(untracked.load(Relaxed), 2);
    assert_eq!(tracked.load(Relaxed), 1);
  }
}
