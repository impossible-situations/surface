use crate::{
    models::*,
    serve::{S, aud},
};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use std::{sync::LazyLock, time::Duration};
use surface::view::{Moment, View, reader::Reader};
use surface::{Ask, At};

const ALL: u32 = 1_000_000;
const APART: i64 = 60;
const STEP: usize = 100;
/// After this many a list goes on as another page, so one page never grows without end.
const MOST: usize = 2000;
const KINDS: [(&str, &str); 4] = [("sale", "Sale"), ("refund", "Refund"), ("fee", "Fee"), ("payout", "Payout")];
static LAST: LazyLock<i64> = LazyLock::new(|| Reader::now().0 / APART * APART);

struct Line {
    id: u32,
    kind: usize,
    sum: i64,
}
/// Entries are worked out from their number, newest last, so a million of them take no room.
fn line(id: u32) -> Line {
    let mix = id.wrapping_mul(2_654_435_761).rotate_left(13);
    let kind = [0, 0, 0, 0, 0, 0, 1, 2, 2, 3][mix as usize % 10];
    let sum = i64::from(mix >> 8) % 20_000 + 100;
    Line { id, kind, sum: if kind == 0 { sum } else { -sum / 3 } }
}
fn when(id: u32) -> i64 {
    *LAST - i64::from(ALL - id) * APART
}

struct Want {
    from: String,
    to: String,
    kinds: Vec<usize>,
    refusal: &'static str,
    newest: u32,
    oldest: u32,
}
impl Want {
    fn new(ask: &Ask) -> Want {
        let (from, to) = (ask.query("from").to_string(), ask.query("to").to_string());
        let kinds = form_urlencoded::parse(ask.address().split_once('?').map_or("", |x| x.1).as_bytes())
            .filter(|x| x.0 == "kind")
            .filter_map(|x| KINDS.iter().position(|k| k.0 == x.1))
            .collect();
        let day = |d: &str, end: bool| ask.reader.day(d, end).map(|m| m.0);
        let from_on = |t: i64| i64::from(ALL) - (*LAST - t).div_euclid(APART);
        let refusal = if !from.is_empty() && !to.is_empty() && from > to { "The first day is after the last." } else { "" };
        let newest = day(&to, true).map_or(ALL, |t| (from_on(t) - 1).clamp(0, i64::from(ALL)) as u32);
        let oldest = day(&from, false).map_or(1, |t| from_on(t).clamp(1, i64::from(ALL) + 1) as u32);
        Want { from, to, kinds, refusal, newest, oldest }
    }
    fn query(&self) -> Vec<(&'static str, String)> {
        let some = |k, v: &String| (!v.is_empty()).then(|| (k, v.clone()));
        some("from", &self.from)
            .into_iter()
            .chain(some("to", &self.to))
            .chain(self.kinds.iter().map(|k| ("kind", KINDS[*k].0.to_string())))
            .collect()
    }
    fn has(&self, l: &Line) -> bool {
        self.kinds.is_empty() || self.kinds.contains(&l.kind)
    }
    fn below(&self, top: u32) -> impl Iterator<Item = Line> {
        (if self.refusal.is_empty() { self.oldest } else { u32::MAX }..=top.min(self.newest)).rev().map(line).filter(|l| self.has(l))
    }
}
fn join(path: &str, q: &[(&str, String)]) -> String {
    if q.is_empty() { path.into() } else { format!("{path}?{}", form_urlencoded::Serializer::new(String::new()).extend_pairs(q).finish()) }
}

fn entry(ask: &Ask, l: &Line) -> View {
    ask.view(
        "entry",
        &Entry {
            id: l.id.to_string(),
            at: Moment(when(l.id)),
            kind: KINDS[l.kind].1.into(),
            words: format!("{} {:05}", ["Till", "Online", "Phone"][l.id as usize % 3], l.id % 99_991),
            sum: aud(l.sum),
        },
    )
}
/// `begin` is where the page the reader is on starts, if that is not the newest.
fn next(ask: &Ask, w: &Want, begin: &str, shown: usize, last: Option<u32>) -> View {
    let Some(id) = last.filter(|id| w.below(id - 1).next().is_some()) else { return ask.view("next", &Next::default()) };
    let to = |more: &[(&'static str, String)], path: &str| {
        let mut q = w.query();
        q.extend(more.iter().filter(|x| !x.1.is_empty()).cloned());
        join(path, &q)
    };
    let (after, begin) = (("after", id.to_string()), ("begin", begin.to_string()));
    if shown >= MOST {
        return ask.view("next", &Next { after: id.to_string(), href: to(&[("begin", after.1)], "/ledger"), from: String::new() });
    }
    ask.view(
        "next",
        &Next {
            after: id.to_string(),
            href: to(&[begin.clone(), ("shown", (shown + STEP).to_string())], "/ledger"),
            from: to(&[begin, after, ("shown", shown.to_string())], "/ledger/more"),
        },
    )
}
fn begin(ask: &Ask) -> u32 {
    ask.query("begin").parse::<u32>().map_or(ALL, |n| n.clamp(1, ALL) - 1)
}

pub async fn page(State(a): S, ask: Ask) -> Response {
    let w = Want::new(&ask);
    let many = ask.query("shown").parse::<usize>().unwrap_or(STEP).clamp(STEP, MOST);
    let lines: Vec<Line> = w.below(begin(&ask)).take(many).collect();
    let without = |k: &str, v: &str| join("/ledger", &w.query().into_iter().filter(|x| !(x.0 == k && x.1 == v)).collect::<Vec<_>>());
    let chips = w
        .query()
        .into_iter()
        .map(|(k, v)| ChipLink {
            href: without(k, &v),
            words: match k {
                "from" => format!("From {v}"),
                "to" => format!("To {v}"),
                _ => KINDS.iter().find(|x| x.0 == v).map_or(String::new(), |x| x.1.into()),
            },
        })
        .collect::<Vec<_>>();
    let main = ask.view(
        "ledger",
        &LedgerPage {
            me: crate::people::called(crate::people::me(&ask)),
            totals: join("/ledger/totals", &w.query()),
            expected: KINDS
                .iter()
                .enumerate()
                .filter(|(i, _)| w.kinds.is_empty() || w.kinds.contains(i))
                .map(|(_, k)| k.1.into())
                .collect(),
            today: ask.reader.today(),
            refusal: w.refusal.into(),
            narrowed: chips.len() as u32,
            chips,
            kinds: KINDS
                .iter()
                .enumerate()
                .map(|(i, k)| Choice { value: k.0.into(), label: k.1.into(), on: w.kinds.contains(&i) })
                .collect(),
            entries: lines.iter().map(|l| entry(&ask, l)).collect(),
            next: next(&ask, &w, ask.query("begin"), lines.len(), lines.last().map(|l| l.id)),
            from: w.from,
            to: w.to,
        },
    );
    a.page(&ask, "/ledger", "Ledger", main)
}

pub async fn more(State(a): S, ask: Ask) -> Response {
    a.slow().await;
    if a.world().refuses() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let w = Want::new(&ask);
    let shown = ask.query("shown").parse::<usize>().unwrap_or(0);
    let Some(after) = ask.query("after").parse::<u32>().ok().filter(|n| *n > 1) else { return StatusCode::BAD_REQUEST.into_response() };
    let lines: Vec<Line> = w.below(after - 1).take(STEP).collect();
    let last = lines.last().map(|l| l.id);
    lines
        .iter()
        .fold(ask.answer(), |p, l| p.put("entries", At::End, &entry(&ask, l)))
        .region("entries-more", &next(&ask, &w, ask.query("begin"), shown + lines.len(), last))
        .send()
}

/// Adds up everything that is wanted, as a report over a large table would, and takes as long as one.
pub async fn totals(State(a): S, ask: Ask) -> Response {
    let w = Want::new(&ask);
    let (wait, no) = {
        let mut world = a.world();
        (world.delay.max(700), world.refuses())
    };
    tokio::time::sleep(Duration::from_millis(wait.into())).await;
    if no {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let sums = tokio::task::spawn_blocking(move || {
        w.below(ALL).fold([(0u32, 0i64); 4], |mut s, l| {
            s[l.kind].0 += 1;
            s[l.kind].1 += l.sum;
            s
        })
    })
    .await
    .unwrap_or_default();
    let view = ask.view(
        "totals",
        &Totals {
            count: sums.iter().map(|s| s.0).sum(),
            all: aud(sums.iter().map(|s| s.1).sum()),
            sums: sums
                .iter()
                .enumerate()
                .filter(|(_, s)| s.0 > 0)
                .map(|(i, s)| Sum { kind: KINDS[i].1.into(), count: s.0, sum: aud(s.1) })
                .collect(),
        },
    );
    if ask.patch { ask.answer().region("totals", &view).send() } else { a.page(&ask, "/ledger", "Totals", view) }
}
