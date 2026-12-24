use crate::{
    changes::{Place, hash},
    held::Drawn,
    http::{Ask, Document, print},
    reads::{Used, anew, clock, code, noted},
};
use axum::{http::StatusCode, response::Response};
use std::{
    collections::HashMap,
    future::Future,
    hash::Hash,
    pin::Pin,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};
use surface_view::View;

type Make<'a, E> = Box<dyn Fn() -> Pin<Box<dyn Future<Output = Result<View, E>> + Send + 'a>> + Send + Sync + 'a>;
struct Part<'a, E> {
    id: &'static str,
    inputs: u64,
    shared: bool,
    main: bool,
    within: Option<usize>,
    make: Make<'a, E>,
}
struct Frame<'a> {
    id: &'static str,
    inputs: u64,
    after: usize,
    make: Box<dyn Fn(&Pieces) -> View + Send + Sync + 'a>,
}

/// The parts inside a frame, drawn.
pub struct Pieces(HashMap<&'static str, Arc<Drawn<'static>>>);
impl Pieces {
    pub fn of(&self, id: &str) -> View {
        self.0.get(id).map_or_else(View::default, |d| View::kept(&d.html))
    }
}

/// A page as parts, each made only if what the person has of it is no longer right.
pub struct Show<'a, E> {
    ask: &'a Ask,
    document: Document,
    parts: Vec<Part<'a, E>>,
    frames: Vec<Frame<'a>>,
    refused: bool,
}

/// What a page says about a part it holds: which drawing it is, and what has to be unchanged for that to be right.
pub(crate) struct Receipt {
    inputs: u64,
    since: Place,
    pub used: Used,
}
const TOPICS: usize = 48;
impl Receipt {
    pub(crate) fn read(held: &str) -> Option<Receipt> {
        let p: Vec<&str> = held.split('~').skip(1).collect();
        let n = |i: usize| u64::from_str_radix(p.get(i)?, 36).ok();
        let topics = p.get(4)?.split('.').filter(|t| !t.is_empty()).map(|t| u64::from_str_radix(t, 36).ok()).collect::<Option<_>>()?;
        Some(Receipt {
            inputs: n(0)?,
            since: Place { order: n(1)?, at: n(2)? },
            used: Used { topics, until: n(3).filter(|u| *u > 0), ..Default::default() },
        })
    }
    fn text(&self) -> String {
        if self.used.loose || self.used.topics.len() > TOPICS {
            return String::new();
        }
        format!(
            "~{}~{}~{}~{}~{}",
            code(self.inputs),
            code(self.since.order),
            code(self.since.at),
            code(self.used.until.unwrap_or(0)),
            self.used.topics.iter().map(|t| code(*t)).collect::<Vec<_>>().join(".")
        )
    }
    pub(crate) fn stands(&self, ask: &Ask) -> bool {
        ask.surface.reads().stands(&self.used, self.since, None, ask.mine().as_deref())
    }
}

struct Kept(Arc<Drawn<'static>>, Used);
enum Made {
    Left,
    View(Arc<Drawn<'static>>, Receipt),
}

impl Ask {
    /// Shows a page as parts. A part that would come out as the person already has it is neither read for nor drawn.
    pub fn show<E>(&self, document: Document) -> Show<'_, E> {
        Show { ask: self, document, parts: vec![], frames: vec![], refused: false }
    }
}
impl<'a, E: Send + 'a> Show<'a, E> {
    /// A part that depends on the whole address and on what it reads through `ask.read`.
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
    /// A part that depends on these and on what it reads, so it stays when only the address changes.
    pub fn part_of<F: Future<Output = Result<View, E>> + Send + 'a>(
        mut self,
        id: &'static str,
        inputs: impl Hash,
        make: impl Fn() -> F + Send + Sync + 'a,
    ) -> Self {
        let a = self.ask;
        let inputs = hash((id, inputs, a.build(), &a.who, &a.reader.language, &a.reader.zone_name));
        self.parts.push(Part {
            id,
            inputs,
            shared: false,
            main: false,
            within: self.frames.len().checked_sub(1),
            make: Box::new(move || Box::pin(make())),
        });
        self
    }
    /// What stands around the parts added after it, each of which can then change without the others. It depends on these and on nothing it reads.
    pub fn frame(mut self, id: &'static str, inputs: impl Hash, make: impl Fn(&Pieces) -> View + Send + Sync + 'a) -> Self {
        let a = self.ask;
        self.frames.push(Frame {
            id,
            inputs: hash(("frame", id, inputs, a.build(), &a.who, &a.reader.language, &a.reader.zone_name)),
            after: self.parts.len(),
            make: Box::new(make),
        });
        self
    }
    /// The last part is the same for everyone who asks for it with the same inputs, so it is drawn once for all of them.
    pub fn shared(mut self) -> Self {
        let r = &self.ask.reader;
        if let Some(p) = self.parts.last_mut() {
            p.shared = true;
            p.inputs = hash((p.id, self.ask.address(), self.ask.build(), &r.language, &r.zone_name))
        }
        self
    }
    /// The page keeps itself up to date while it is open.
    pub fn live(mut self) -> Self {
        self.document.live = true;
        self
    }
    /// The page again, with what was wrong with a form on it.
    pub fn refused(mut self) -> Self {
        self.refused = true;
        self
    }

    pub async fn send(self) -> Result<Response, E> {
        let Show { ask, mut document, parts, frames, refused } = self;
        let stands: Vec<bool> = frames
            .iter()
            .map(|f| {
                ask.only.is_some()
                    || ask.patch && !document.shared && ask.holds(f.id).and_then(Receipt::read).is_some_and(|r| r.inputs == f.inputs)
            })
            .collect();
        let made =
            futures_util::future::try_join_all(parts.iter().map(|p| p.run(ask, document.shared || p.within.is_some_and(|f| !stands[f]))))
                .await?;
        let apart = ask.own.apart();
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
            // What a refused form shows is right for this answer and no other.
            if !document.shared && !(p.main && !ask.reads()) {
                ask.receipts.lock().unwrap().insert(p.id.into(), r.text());
            }
            regions.push((p.id, v));
        }
        if ask.surface.proofs().is_some() && !document.shared && ask.reads() {
            prove(ask, &parts, &regions, &since).await
        }
        let mut out: Vec<(&str, Arc<Drawn<'_>>, String)> = vec![];
        for (n, f) in frames.iter().enumerate().rev().filter(|f| !stands[f.0]) {
            let inside: Vec<_> = regions.iter().filter(|r| parts.iter().any(|p| p.id == r.0 && p.within == Some(n))).cloned().collect();
            regions.retain(|r| !inside.iter().any(|i| i.0 == r.0));
            let holds = if document.shared {
                String::new()
            } else {
                inside.iter().filter_map(|(id, v)| Some(format!("{id}={}", ask.fingerprint(id, v, None)?.0))).collect::<Vec<_>>().join(",")
            };
            let v = Arc::new(Drawn::new(String::from((f.make)(&Pieces(inside.into_iter().collect())))));
            if !document.shared {
                ask.receipts.lock().unwrap().insert(
                    f.id.into(),
                    Receipt { inputs: f.inputs, since: ask.surface.reads().changes.place(), used: Used::default() }.text(),
                );
            }
            named = true;
            let at =
                regions.iter().position(|r| parts.iter().position(|p| p.id == r.0).is_some_and(|i| i >= f.after)).unwrap_or(regions.len());
            out.push((f.id, v, holds));
            regions.insert(at, (f.id, out.last().expect("just put there").1.clone()));
        }
        let mut r = if ask.patch {
            let mut a = ask.answer().of(document.kind);
            if document.shared {
                a = a.public()
            }
            if named {
                a = a.title(&document.title)
            }
            for (id, v) in &regions {
                a = a.part(id, v, out.iter().find(|o| o.0 == *id).map_or("", |o| &o.2))
            }
            if left {
                a = a.partly()
            }
            if document.live && ask.reads() && !regions.is_empty() {
                a = a.follows()
            }
            a.send()
        } else {
            ask.whole(
                &regions.iter().map(|(id, v)| (*id, &**v)).collect::<Vec<_>>(),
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
    /// `whole` is for an answer that has to have this in it, whatever the page holds.
    async fn run(&self, ask: &Ask, whole: bool) -> Result<Made, E> {
        let reads = ask.surface.reads();
        let fixed = !(self.main && !ask.reads());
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
            ask.own.tally.left.fetch_add(1, Relaxed);
            return Ok(Made::Left);
        }
        let key = reads.key(("part", self.inputs));
        if self.shared
            && fixed
            && let Some((k, _, since)) = reads.made::<Kept>(key, ask.mine().as_deref())
        {
            return Ok(Made::View(k.0.clone(), Receipt { inputs: self.inputs, since, used: k.1.clone() }));
        }
        let since = reads.changes.place();
        let (v, used) = noted((self.make)()).await;
        reads.counts.drawn.fetch_add(1, Relaxed);
        ask.own.tally.drawn.fetch_add(1, Relaxed);
        let v = Arc::new(Drawn::new(String::from(v?)));
        if self.shared && fixed {
            if used.personal {
                eprintln!(
                    "part {} is marked shared, but it read something for one person ({}), so it is drawn for each.",
                    self.id,
                    used.names.join(", ")
                )
            } else if !used.loose {
                // What it prints of the time is allowed to be this old.
                let told = Used { until: Some(used.until.unwrap_or(u64::MAX).min(clock() + 60_000)), ..used.clone() };
                reads.store(key, Arc::new(Kept(v.clone(), used.clone())), told, since, v.html.len());
            }
        }
        Ok(Made::View(v, Receipt { inputs: self.inputs, since, used }))
    }
}

/// Makes every part again from nothing, and says which would have been wrong.
async fn prove<'a, E: Send + 'a>(
    ask: &Ask,
    parts: &[Part<'a, E>],
    sent: &[(&'static str, Arc<Drawn<'static>>)],
    since: &HashMap<&str, Place>,
) {
    let Some(proofs) = ask.surface.proofs() else { return };
    for p in parts.iter().filter(|p| ask.only.as_ref().is_none_or(|o| o.contains(p.id))) {
        let drawn = sent.iter().find(|s| s.0 == p.id);
        let shown = match drawn {
            Some(s) => {
                let html = plain(&s.1.html);
                if let Some(is) = ask.fingerprint(p.id, &s.1, None) {
                    proofs.lock().unwrap().insert(print(&is.0).into(), html.clone());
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
        // Another program's change may be on its way here, which is late but not lost.
        let changes = &ask.surface.reads().changes;
        if !changes.all_told(Duration::from_secs(5)).await {
            eprintln!("{} on {} could not be proved, because the changes behind it were not heard in time.", p.id, ask.address());
            continue;
        }
        let topics: Vec<u64> = used.topics.iter().copied().collect();
        if !changes.untouched(&topics, before) {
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
/// A part without what the clock changes by itself.
fn plain(html: &str) -> String {
    let mut pieces = html.split("<time");
    pieces.next().into_iter().map(String::from).chain(pieces.map(|p| p.split_once("</time>").map_or(p, |x| x.1).to_string())).collect()
}
