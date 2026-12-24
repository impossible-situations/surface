//! A page drawn once from what is known, with the rest finished for each request.
use crate::{
    expr::{Expr, Form, Vars},
    ir::{Ir, Plan},
    reader::Reader,
    render::{Out, Stopped},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

pub const LATER: &str = "$later";
pub(crate) fn name(v: &Value) -> Option<&str> {
    v.as_object().filter(|o| o.len() == 1)?.get(LATER)?.as_str()
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Piece {
    Html(String),
    Wait(Box<Ir>, Map<String, Value>),
}

/// It holds no reader and none of the values it waits for, so one copy serves everyone, from memory or from a store.
#[derive(Serialize, Deserialize)]
pub struct Kept {
    view: String,
    markdown: bool,
    pieces: Vec<Piece>,
}

fn paths<'e>(e: &'e Expr, f: &mut dyn FnMut(&'e [String])) {
    match e {
        Expr::Path(p) => f(p),
        Expr::Not(a) | Expr::As(a, _) | Expr::Show(a, _) => paths(a, f),
        Expr::Bin(_, a, b) => {
            paths(a, f);
            paths(b, f)
        }
        Expr::Cond(a, b, c) => {
            paths(a, f);
            paths(b, f);
            paths(c, f)
        }
        Expr::Call(a, _, v) => {
            paths(a, f);
            v.iter().for_each(|x| paths(x, f))
        }
        Expr::Concat(v) => v.iter().for_each(|x| paths(x, f)),
        Expr::Str(_) | Expr::Int(_) | Expr::Bool(_) => {}
    }
}
/// Times print by the reader's own clock, so a page kept for everyone cannot hold one.
fn timed(e: &Expr) -> bool {
    match e {
        Expr::Show(_, Form::Moment(_)) => true,
        Expr::Call(a, m, v) => matches!(m.as_str(), "ago" | "date" | "time" | "usual" | "day" | "short") || timed(a) || v.iter().any(timed),
        Expr::Not(a) | Expr::As(a, _) | Expr::Show(a, _) => timed(a),
        Expr::Bin(_, a, b) => timed(a) || timed(b),
        Expr::Cond(a, b, c) => timed(a) || timed(b) || timed(c),
        Expr::Concat(v) => v.iter().any(timed),
        _ => false,
    }
}
fn walk<'v>(p: &[String], v: &Vars<'v>) -> (Option<&'v Value>, usize) {
    let Some(mut x) = v.names.iter().rev().find(|x| x.0 == p[0]).map(|x| x.1) else { return (None, 0) };
    for (i, f) in p[1..].iter().enumerate() {
        if name(x).is_some() {
            return (Some(x), i + 1);
        }
        x = &x[f.as_str()]
    }
    (Some(x), p.len())
}
pub(crate) fn later(e: &Expr, v: &Vars<'_>) -> bool {
    let mut waits = timed(e);
    paths(e, &mut |p| waits |= walk(p, v).0.is_some_and(|x| name(x).is_some()));
    waits
}
/// Whether this piece of a view cannot be drawn yet. What is inside it is asked in its turn.
pub(crate) fn waits(n: &Ir, v: &Vars<'_>) -> bool {
    match n {
        Ir::Raw(_) | Ir::Text(_) => false,
        Ir::Attr(_, e) | Ir::Print(e) | Ir::Drawn(e) => later(e, v),
        Ir::Group(when, each, _) => when.iter().chain(each.iter().map(|x| &x.1)).any(|e| later(e, v)),
        Ir::El(t) => {
            t.when
                .iter()
                .map(|x| &x.0)
                .chain(t.each.iter().map(|x| &x.1))
                .chain(t.bind.iter().map(|x| &x.0))
                .chain(&t.live_text)
                .any(|e| later(e, v))
                || t.root.as_ref().is_some_and(|r| r.iter().any(|n| v.names.iter().any(|x| x.0 == n && holds(x.1))))
        }
    }
}
fn holds(v: &Value) -> bool {
    name(v).is_some()
        || match v {
            Value::Array(l) => l.iter().any(holds),
            Value::Object(o) => o.values().any(holds),
            _ => false,
        }
}

fn needs<'e>(n: &'e Ir, bound: &mut Vec<&'e str>, out: &mut dyn FnMut(&'e [String])) {
    let of = |e: &'e Expr, bound: &[&str], out: &mut dyn FnMut(&'e [String])| {
        paths(e, &mut |p| {
            if !bound.contains(&p[0].as_str()) {
                out(p)
            }
        })
    };
    let at = bound.len();
    match n {
        Ir::Raw(_) | Ir::Text(_) => {}
        Ir::Attr(_, e) | Ir::Print(e) | Ir::Drawn(e) => of(e, bound, out),
        Ir::Group(when, each, kids) => {
            if let Some(e) = when {
                of(e, bound, out)
            }
            if let Some((n, e)) = each {
                of(e, bound, out);
                bound.push(n)
            }
            for k in kids {
                needs(k, bound, out)
            }
        }
        Ir::El(t) => {
            if let Some((e, _)) = &t.when {
                of(e, bound, out)
            }
            if let Some((n, e, _)) = &t.each {
                of(e, bound, out);
                bound.push(n)
            }
            for e in t.attrs.iter().map(|x| &x.1).chain(t.bind.iter().map(|x| &x.0)).chain(&t.live_text) {
                of(e, bound, out)
            }
            for r in t.root.iter().flatten() {
                out(std::slice::from_ref(r))
            }
            for k in &t.kids {
                needs(k, bound, out)
            }
        }
    }
    bound.truncate(at);
}
/// Puts a piece aside with the few values it reads, so nothing else has to be kept for it.
pub(crate) fn set_aside(pieces: &mut Vec<Piece>, o: &mut String, n: &Ir, v: &Vars<'_>) {
    if !o.is_empty() {
        pieces.push(Piece::Html(std::mem::take(o)))
    }
    let mut scope = Map::new();
    needs(n, &mut vec![], &mut |p| {
        let (Some(x), steps) = walk(p, v) else { return };
        let mut at = &mut scope;
        for f in &p[..steps - 1] {
            let next = at.entry(f.clone()).or_insert_with(|| Value::Object(Map::new()));
            let Value::Object(o) = next else { return };
            at = o;
        }
        at.insert(p[steps - 1].clone(), x.clone());
    });
    pieces.push(Piece::Wait(Box::new(n.clone()), scope));
}

/// Draws a page as far as it can be drawn without its `Later` values and without knowing who reads it.
pub fn keep(p: &Plan, model: &Value, reader: &Reader, work: u64) -> Result<Kept, Stopped> {
    let mut v = Vars { names: model.as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), v)).collect(), reader };
    let mut out = Out { markdown: p.markdown, name: &p.name, o: String::with_capacity(8 * 1024), left: work, kept: Some(vec![]) };
    out.all(&p.ir, &mut v, false)?;
    let mut pieces = out.kept.take().unwrap_or_default();
    pieces.push(Piece::Html(out.o));
    Ok(Kept { view: p.name.clone(), markdown: p.markdown, pieces })
}

impl Kept {
    /// The names of the values this waits for, each once.
    pub fn names(&self) -> BTreeSet<&str> {
        fn each<'k>(v: &'k Value, out: &mut BTreeSet<&'k str>) {
            if let Some(n) = name(v) {
                out.insert(n);
            } else {
                match v {
                    Value::Array(l) => l.iter().for_each(|x| each(x, out)),
                    Value::Object(o) => o.values().for_each(|x| each(x, out)),
                    _ => {}
                }
            }
        }
        let mut out = BTreeSet::new();
        for p in &self.pieces {
            if let Piece::Wait(_, s) = p {
                s.values().for_each(|v| each(v, &mut out))
            }
        }
        out
    }
    /// How many pieces are finished for each request.
    pub fn waiting(&self) -> usize {
        self.pieces.iter().filter(|p| matches!(p, Piece::Wait(..))).count()
    }
    /// Finishes the page. A value nobody has is `null`, so a view that has something to say about that needs a value which says so.
    pub fn finish(&self, known: &HashMap<&str, Value>, reader: &Reader, work: u64) -> Result<String, Stopped> {
        let mut out = Out {
            markdown: self.markdown,
            name: &self.view,
            o: String::with_capacity(self.pieces.iter().map(|p| if let Piece::Html(h) = p { h.len() } else { 64 }).sum()),
            left: work,
            kept: None,
        };
        for p in &self.pieces {
            match p {
                Piece::Html(h) => out.o.push_str(h),
                Piece::Wait(n, scope) => {
                    let scope: Vec<(&str, std::borrow::Cow<'_, Value>)> =
                        scope.iter().map(|(k, v)| (k.as_str(), known_in(v, known))).collect();
                    let mut v = Vars { names: scope.iter().map(|(k, v)| (*k, &**v)).collect(), reader };
                    out.all(std::slice::from_ref(n), &mut v, false)?;
                }
            }
        }
        Ok(out.o)
    }
}
fn known_in<'k>(v: &'k Value, known: &'k HashMap<&str, Value>) -> std::borrow::Cow<'k, Value> {
    use std::borrow::Cow;
    if let Some(n) = name(v) {
        return known.get(n).map_or(Cow::Owned(Value::Null), Cow::Borrowed);
    }
    if !holds(v) {
        return Cow::Borrowed(v);
    }
    Cow::Owned(match v {
        Value::Array(l) => l.iter().map(|x| known_in(x, known).into_owned()).collect(),
        Value::Object(o) => o.iter().map(|(k, x)| (k.clone(), known_in(x, known).into_owned())).collect::<Map<_, _>>().into(),
        v => v.clone(),
    })
}
