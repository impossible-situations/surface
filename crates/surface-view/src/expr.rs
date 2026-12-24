use crate::{
    Moment, Money, Ty, near,
    reader::{Look, Reader},
};
use serde_json::Value;
use std::borrow::Cow;

type Op = &'static str;
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Expr {
    Str(String),
    Int(i64),
    Bool(bool),
    Path(Vec<String>),
    Not(Box<Expr>),
    Bin(#[serde(deserialize_with = "op")] Op, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, String, Vec<Expr>),
    Concat(Vec<Expr>),
    As(Box<Expr>, Ty),
    Show(Box<Expr>, Form),
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Form {
    Number,
    Money,
    Moment(Look),
    Link,
    Encoded,
}

#[derive(Clone, Debug)]
pub enum Act {
    Set(Expr, Expr),
    Push(Expr),
    Remove(Expr, Expr),
    Move(Expr, Expr, i64),
    Own(String, Vec<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Id(String),
    Str(String),
    Int(i64),
    Op(&'static str),
}

pub type R<T> = Result<T, (String, Option<String>)>;
fn err<T>(t: impl Into<String>) -> R<T> {
    Err((t.into(), None))
}

const OPS: [&str; 18] = ["==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "?", ":", "+", "-", "(", ")", ".", ",", "="];
fn op<'d, D: serde::Deserializer<'d>>(d: D) -> Result<&'static str, D::Error> {
    let s = <String as serde::Deserialize>::deserialize(d)?;
    OPS.into_iter().find(|o| *o == s).ok_or_else(|| serde::de::Error::custom(format!("`{s}` is not an operator")))
}

/// Every step over an expression calls itself, so this is also as deep as one can be.
const LONG: usize = 200;

fn lex(s: &str) -> R<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    'n: while i < c.len() {
        if out.len() == LONG {
            return err("the expression is too long: work it out in the handler");
        }
        let x = c[i];
        if x.is_whitespace() {
            i += 1;
            continue;
        }
        if x.is_alphabetic() || x == '_' {
            let a = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1
            }
            out.push(Tok::Id(c[a..i].iter().collect()));
            continue;
        }
        if x.is_ascii_digit() {
            let a = i;
            while i < c.len() && c[i].is_ascii_digit() {
                i += 1
            }
            let Ok(n) = c[a..i].iter().collect::<String>().parse() else { return err("the number is too large") };
            out.push(Tok::Int(n));
            continue;
        }
        if x == '\'' {
            let a = i + 1;
            i += 1;
            while i < c.len() && c[i] != '\'' {
                i += 1
            }
            if i == c.len() {
                return err("the text literal has no closing quote");
            }
            out.push(Tok::Str(c[a..i].iter().collect()));
            i += 1;
            continue;
        }
        for op in OPS {
            if op.chars().eq(c[i..].iter().take(op.len()).copied()) {
                out.push(Tok::Op(op));
                i += op.len();
                continue 'n;
            }
        }
        return err(format!("`{x}` has no meaning in a view expression"));
    }
    Ok(out)
}

struct P {
    t: Vec<Tok>,
    i: usize,
}
impl P {
    fn op(&mut self, o: &str) -> bool {
        if matches!(self.t.get(self.i), Some(Tok::Op(x)) if *x == o) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, o: &str) -> R<()> {
        if self.op(o) { Ok(()) } else { err(format!("expected `{o}`")) }
    }
    fn cond(&mut self) -> R<Expr> {
        let c = self.bin(0)?;
        if self.op("?") {
            let a = self.cond()?;
            self.need(":")?;
            let b = self.cond()?;
            return Ok(Expr::Cond(c.into(), a.into(), b.into()));
        }
        Ok(c)
    }
    fn bin(&mut self, lv: usize) -> R<Expr> {
        const L: [&[&str]; 4] = [&["||"], &["&&"], &["==", "!=", "<=", ">=", "<", ">"], &["+", "-"]];
        if lv == L.len() {
            return self.un();
        }
        let mut l = self.bin(lv + 1)?;
        while let Some(Tok::Op(o)) = self.t.get(self.i).cloned() {
            if !L[lv].contains(&o) {
                break;
            }
            self.i += 1;
            l = Expr::Bin(o, l.into(), self.bin(lv + 1)?.into());
        }
        Ok(l)
    }
    fn un(&mut self) -> R<Expr> {
        if self.op("!") {
            return Ok(Expr::Not(self.un()?.into()));
        }
        let mut e = match self.t.get(self.i).cloned() {
            Some(Tok::Str(s)) => {
                self.i += 1;
                Expr::Str(s)
            }
            Some(Tok::Int(n)) => {
                self.i += 1;
                Expr::Int(n)
            }
            Some(Tok::Op("(")) => {
                self.i += 1;
                let e = self.cond()?;
                self.need(")")?;
                e
            }
            Some(Tok::Id(s)) => {
                self.i += 1;
                match s.as_str() {
                    "true" => Expr::Bool(true),
                    "false" => Expr::Bool(false),
                    _ => Expr::Path(vec![s]),
                }
            }
            _ => return err("the expression ends where a value should be"),
        };
        while self.op(".") {
            let Some(Tok::Id(n)) = self.t.get(self.i).cloned() else { return err("expected a field after `.`") };
            self.i += 1;
            if self.op("(") {
                let mut a = vec![];
                while !self.op(")") {
                    a.push(self.cond()?);
                    if !self.op(",") {
                        self.need(")")?;
                        break;
                    }
                }
                e = Expr::Call(e.into(), n, a);
            } else if let Expr::Path(p) = &mut e {
                p.push(n)
            } else {
                return err("a field is read from a path only");
            }
        }
        Ok(e)
    }
}

pub fn parse(s: &str) -> R<Expr> {
    let mut p = P { t: lex(s)?, i: 0 };
    let e = p.cond()?;
    if p.i < p.t.len() {
        return err(format!("`{s}` has text after its end"));
    }
    Ok(e)
}

pub fn parse_act(s: &str) -> R<Act> {
    let t = lex(s)?;
    if let (Some(Tok::Id(f)), Some(Tok::Op("("))) = (t.first(), t.get(1)) {
        let mut p = P { i: 2, t: t.clone() };
        let mut a = vec![];
        while !p.op(")") {
            a.push(p.cond()?);
            if !p.op(",") {
                p.need(")")?;
                break;
            }
        }
        return Ok(Act::Own(f.clone(), a));
    }
    if let Some(k) = t.iter().position(|x| *x == Tok::Op("=")) {
        let l = P { t: t[..k].to_vec(), i: 0 }.cond()?;
        let r = P { t: t[k + 1..].to_vec(), i: 0 }.cond()?;
        return Ok(Act::Set(l, r));
    }
    let neg = matches!(t.as_slice(), [.., Tok::Op("-"), Tok::Int(_), Tok::Op(")")]);
    let t: Vec<Tok> = if neg {
        let mut t = t;
        let n = t.len();
        t.remove(n - 3);
        t
    } else {
        t
    };
    match (P { t, i: 0 }).cond()? {
        Expr::Call(l, m, mut a) => match (m.as_str(), a.len()) {
            ("push", 0) => Ok(Act::Push(*l)),
            ("remove", 1) => Ok(Act::Remove(*l, a.remove(0))),
            ("move", 2) => match a.pop() {
                Some(Expr::Int(n)) => Ok(Act::Move(*l, a.remove(0), if neg { -n } else { n })),
                _ => err("move takes an item and a whole number"),
            },
            _ => Err((
                format!("`{m}` is not a change a view can make"),
                Some("use `=`, push(), remove(item), move(item, n), or name a function the component's .ts exports".into()),
            )),
        },
        _ => Err((
            "this reads a value and changes nothing".into(),
            Some("write `path = value`, or call push(), remove(item) or move(item, n)".into()),
        )),
    }
}

pub struct Env {
    pub names: Vec<(String, Ty, bool)>,
}
impl Env {
    pub fn get(&self, n: &str) -> R<&(String, Ty, bool)> {
        self.names.iter().rev().find(|x| x.0 == n).ok_or_else(|| {
            (
                format!("`{n}` is not a field of this component"),
                near(n, self.names.iter().map(|x| &x.0)).map(|h| format!("did you mean `{h}`?")),
            )
        })
    }
    pub fn live(&self, e: &Expr) -> R<bool> {
        let mut r = vec![];
        roots(e, &mut r);
        let mut l = vec![];
        for n in r {
            let x = self.get(&n)?;
            l.push((x.0.clone(), x.2))
        }
        match (l.iter().find(|x| x.1), l.iter().find(|x| !x.1)) {
            (Some(a), Some(b)) => Err((
                format!("`{}` changes in the browser and `{}` stays on the server", a.0, b.0),
                Some(format!("list `{}` in the `live` attribute, or split the expression", b.0)),
            )),
            (a, _) => Ok(a.is_some()),
        }
    }
    pub fn ty(&self, e: &Expr) -> R<Ty> {
        Ok(match e {
            Expr::Str(_) | Expr::Concat(_) => { if let Expr::Concat(v) = e { for x in v { let t = self.ty(x)?; if !t.prints() { return err(format!("{} does not print as text", t.name())) } } } Ty::Str }
            Expr::Int(_) => Ty::Int, Expr::Bool(_) => Ty::Bool,
            Expr::As(_, t) => t.clone(),
            Expr::Show(..) => Ty::Str,
            Expr::Path(p) => {
                let mut t = self.get(&p[0])?.1.clone();
                for f in &p[1..] {
                    let Ty::Struct(s) = &t else { return err(format!("{} has no field `{f}`", t.name())) };
                    t = s.fields.iter().find(|x| x.0 == *f).map(|x| x.1.clone()).ok_or_else(|| (format!("{} has no field `{f}`", s.name), near(f, s.fields.iter().map(|x| &x.0)).map(|h| format!("did you mean `{h}`?")).or_else(|| Some(format!("its fields are {}", s.fields.iter().map(|x| x.0.clone()).collect::<Vec<_>>().join(", "))))))?;
                }
                t
            }
            Expr::Not(x) => { self.want(x, &Ty::Bool)?; Ty::Bool }
            Expr::Cond(c, a, b) => { self.want(c, &Ty::Bool)?; let t = self.ty(a)?; let u = self.ty(b)?; if t != u { return err(format!("the two results are {} and {}", t.name(), u.name())) } t }
            Expr::Bin(o, a, b) => match *o {
                "&&" | "||" => { self.want(a, &Ty::Bool)?; self.want(b, &Ty::Bool)?; Ty::Bool }
                "+" if self.ty(a)? == Ty::Str => { self.want(b, &Ty::Str)?; Ty::Str }
                "+" | "-" => { self.want(a, &Ty::Int)?; self.want(b, &Ty::Int)?; Ty::Int }
                "==" | "!=" => { let t = self.ty(a)?; if matches!(t, Ty::List(_) | Ty::Struct(_)) { return err(format!("{} cannot be compared", t.name())) } self.want(b, &t)?; Ty::Bool }
                _ => match self.ty(a)? {
                    Ty::Moment => { self.want(b, &Ty::Moment)?; Ty::Bool }
                    Ty::Money => return Err(("money has no order until both sides share a currency".into(), Some("use a.above(b), which is false when the currencies differ".into()))),
                    _ => { self.want(a, &Ty::Int)?; self.want(b, &Ty::Int)?; Ty::Bool }
                }
            },
            Expr::Call(x, m, a) => match (self.ty(x)?, m.as_str(), a.len()) {
                (Ty::List(_), "len", 0) => Ty::Int,
                (Ty::List(_) | Ty::Str | Ty::View | Ty::Wrong, "is_empty", 0) => Ty::Bool,
                (Ty::Str, "trim", 0) => Ty::Str,
                (Ty::Moment, "ago" | "date" | "time" | "usual" | "day" | "short", 0) => Ty::Str,
                (Ty::Wrong, "at", 1) => { self.want(&a[0], &Ty::Str)?; Ty::Str }
                (Ty::Int, "count", 2) => { self.want(&a[0], &Ty::Str)?; self.want(&a[1], &Ty::Str)?; Ty::Str }
                (Ty::List(t), "contains", 1) => { self.want(&a[0], &t)?; Ty::Bool }
                (Ty::Money, "above", 1) => { self.want(&a[0], &Ty::Money)?; Ty::Bool }
                (Ty::Str, "len", 0) => return Err(("text has no len() in a view, because Rust counts bytes and the browser counts UTF-16 units".into(), Some("use is_empty(), or compute it in the handler".into()))),
                (t, m, _) => return Err((format!("{} has no `{m}` in a view", t.name()), Some("a list has len(), is_empty() and contains(x); text has is_empty() and trim(); a number has count('one', 'many'); a moment has ago(), date(), time(), day() and short(); money has above(x); what is wrong with a form has at(field)".into()))),
            },
        })
    }
    pub fn want(&self, e: &Expr, t: &Ty) -> R<()> {
        if let (Expr::Str(s), Ty::Enum(n, vs)) = (e, t) {
            return if vs.contains(s) {
                Ok(())
            } else {
                Err((
                    format!("`{s}` is not a {n}"),
                    near(s, vs.iter()).map(|h| format!("did you mean '{h}'?")).or_else(|| Some(format!("it is one of {}", vs.join(", ")))),
                ))
            };
        }
        if let (Expr::Cond(c, a, b), Ty::Enum(..)) = (e, t) {
            self.want(c, &Ty::Bool)?;
            self.want(a, t)?;
            return self.want(b, t);
        }
        let g = self.ty(e)?;
        if g == *t { Ok(()) } else { err(format!("this is {} where {} is needed", g.name(), t.name())) }
    }
}

pub fn roots(e: &Expr, o: &mut Vec<String>) {
    match e {
        Expr::Path(p) => o.push(p[0].clone()),
        Expr::Not(a) => roots(a, o),
        Expr::Bin(_, a, b) => {
            roots(a, o);
            roots(b, o)
        }
        Expr::Cond(a, b, c) => {
            roots(a, o);
            roots(b, o);
            roots(c, o)
        }
        Expr::Call(a, _, v) => {
            roots(a, o);
            v.iter().for_each(|x| roots(x, o))
        }
        Expr::Concat(v) => v.iter().for_each(|x| roots(x, o)),
        Expr::As(a, _) | Expr::Show(a, _) => roots(a, o),
        _ => {}
    }
}

pub fn subst(e: &Expr, f: &mut dyn FnMut(&[String]) -> Option<Expr>) -> Expr {
    let mut s = |x: &Expr| Box::new(subst(x, f));
    match e {
        Expr::Path(p) => f(p).unwrap_or_else(|| e.clone()),
        Expr::Not(a) => Expr::Not(s(a)),
        Expr::Bin(o, a, b) => Expr::Bin(o, s(a), s(b)),
        Expr::Cond(a, b, c) => Expr::Cond(s(a), s(b), s(c)),
        Expr::Call(a, m, v) => Expr::Call(s(a), m.clone(), v.iter().map(|x| *s(x)).collect()),
        Expr::Concat(v) => Expr::Concat(v.iter().map(|x| *s(x)).collect()),
        Expr::As(a, t) => Expr::As(s(a), t.clone()),
        Expr::Show(a, k) => Expr::Show(s(a), *k),
        _ => e.clone(),
    }
}

/// Settles whatever the source alone decides, so a component's unused branches never reach the page.
pub fn fold(e: Expr) -> Expr {
    let f = |x: Box<Expr>| fold(*x);
    match e {
        Expr::As(x, t) => match f(x) {
            x @ (Expr::Str(_) | Expr::Int(_) | Expr::Bool(_)) => x,
            x => Expr::As(x.into(), t),
        },
        Expr::Not(a) => match f(a) {
            Expr::Bool(b) => Expr::Bool(!b),
            a => Expr::Not(a.into()),
        },
        Expr::Cond(c, a, b) => match f(c) {
            Expr::Bool(true) => f(a),
            Expr::Bool(false) => f(b),
            c => Expr::Cond(c.into(), f(a).into(), f(b).into()),
        },
        Expr::Bin(o, a, b) => match (o, f(a), f(b)) {
            ("&&", Expr::Bool(true), x) | ("&&", x, Expr::Bool(true)) | ("||", Expr::Bool(false), x) | ("||", x, Expr::Bool(false)) => x,
            ("&&", Expr::Bool(false), _) | ("&&", _, Expr::Bool(false)) => Expr::Bool(false),
            ("||", Expr::Bool(true), _) | ("||", _, Expr::Bool(true)) => Expr::Bool(true),
            ("==", Expr::Str(a), Expr::Str(b)) => Expr::Bool(a == b),
            ("!=", Expr::Str(a), Expr::Str(b)) => Expr::Bool(a != b),
            ("+", Expr::Str(a), Expr::Str(b)) => Expr::Str(a + &b),
            ("==", Expr::Concat(v), Expr::Str(s)) if s.is_empty() && v.iter().any(|x| matches!(x, Expr::Str(s) if !s.is_empty())) => {
                Expr::Bool(false)
            }
            ("!=", Expr::Concat(v), Expr::Str(s)) if s.is_empty() && v.iter().any(|x| matches!(x, Expr::Str(s) if !s.is_empty())) => {
                Expr::Bool(true)
            }
            (o, a, b) => Expr::Bin(o, a.into(), b.into()),
        },
        Expr::Call(x, m, a) => match (f(x), m.as_str()) {
            (Expr::Str(s), "is_empty") => Expr::Bool(s.is_empty()),
            (x, _) => Expr::Call(x.into(), m, a.into_iter().map(fold).collect()),
        },
        Expr::Concat(v) => {
            let mut out: Vec<Expr> = vec![];
            for x in v.into_iter().map(fold).flat_map(|x| match x {
                Expr::Concat(v) => v,
                x => vec![x],
            }) {
                if let (Some(Expr::Str(l)), Expr::Str(r)) = (out.last_mut(), &x) { l.push_str(r) } else { out.push(x) }
            }
            out.retain(|x| !matches!(x, Expr::Str(s) if s.is_empty()));
            match out.len() {
                0 => Expr::Str(String::new()),
                1 if matches!(out[0], Expr::Str(_)) => out.remove(0),
                _ => Expr::Concat(out),
            }
        }
        e => e,
    }
}

pub struct Vars<'a> {
    pub names: Vec<(&'a str, &'a Value)>,
    pub reader: &'a Reader,
}

#[derive(Clone, Debug)]
pub enum V<'a> {
    Held(&'a Value),
    Text(Cow<'a, str>),
    Int(i64),
    Bool(bool),
}
static NONE: Value = Value::Null;

impl<'a> V<'a> {
    pub fn yes(&self) -> bool {
        matches!(self, V::Bool(true) | V::Held(Value::Bool(true)))
    }
    pub fn flag(&self) -> Option<bool> {
        match self {
            V::Bool(b) | V::Held(Value::Bool(b)) => Some(*b),
            _ => None,
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            V::Int(n) => Some(*n),
            V::Held(x) => x.as_i64(),
            _ => None,
        }
    }
    pub fn held(&self) -> &'a Value {
        if let V::Held(x) = self { x } else { &NONE }
    }
    pub fn list(&self) -> &'a [Value] {
        self.held().as_array().map_or(&[], |l| l)
    }
    pub fn text(self) -> Cow<'a, str> {
        match self {
            V::Text(s) => s,
            V::Held(Value::String(s)) => Cow::Borrowed(s),
            V::Held(Value::Null) => "".into(),
            V::Held(x) => x.to_string().into(),
            V::Int(n) => n.to_string().into(),
            V::Bool(b) => (if b { "true" } else { "false" }).into(),
        }
    }
    fn str(&self) -> Option<&str> {
        match self {
            V::Text(s) => Some(s),
            V::Held(x) => x.as_str(),
            _ => None,
        }
    }
    fn same(&self, o: &V<'_>) -> bool {
        match (self, o) {
            (V::Held(a), V::Held(b)) => a == b,
            _ => match (self.str(), o.str()) {
                (Some(a), Some(b)) => a == b,
                (None, None) => match (self.int(), o.int()) {
                    (Some(a), Some(b)) => a == b,
                    (None, None) => self.flag().is_some() && self.flag() == o.flag(),
                    _ => false,
                },
                _ => false,
            },
        }
    }
}

pub fn eval<'a>(e: &'a Expr, v: &Vars<'a>) -> V<'a> {
    let said = |s: String| V::Text(s.into());
    match e {
        Expr::Str(s) => V::Text(s.as_str().into()),
        Expr::Int(n) => V::Int(*n),
        Expr::Bool(b) => V::Bool(*b),
        Expr::Path(p) => {
            let mut x = v.names.iter().rev().find(|x| x.0 == p[0]).map_or(&NONE, |x| x.1);
            for f in &p[1..] {
                x = &x[f.as_str()]
            }
            V::Held(x)
        }
        Expr::Not(a) => V::Bool(!eval(a, v).yes()),
        Expr::Cond(c, a, b) => {
            if eval(c, v).yes() {
                eval(a, v)
            } else {
                eval(b, v)
            }
        }
        Expr::Bin(o, a, b) => {
            let l = eval(a, v);
            match *o {
                "&&" if !l.yes() => return V::Bool(false),
                "||" if l.yes() => return V::Bool(true),
                _ => {}
            }
            let r = eval(b, v);
            match *o {
                "&&" | "||" => return r,
                "==" => return V::Bool(l.same(&r)),
                "!=" => return V::Bool(!l.same(&r)),
                "+" if l.str().is_some() => return said(l.text().into_owned() + &r.text()),
                _ => {}
            }
            let (l, r) = (l.int().unwrap_or(0), r.int().unwrap_or(0));
            match *o {
                "+" => V::Int(l.saturating_add(r)),
                "-" => V::Int(l.saturating_sub(r)),
                "<" => V::Bool(l < r),
                ">" => V::Bool(l > r),
                "<=" => V::Bool(l <= r),
                _ => V::Bool(l >= r),
            }
        }
        Expr::Call(x, m, a) => {
            let x = eval(x, v);
            match m.as_str() {
                "len" => V::Int(x.list().len() as i64),
                "is_empty" => V::Bool(match &x {
                    V::Held(Value::Array(l)) => l.is_empty(),
                    V::Held(Value::Object(m)) => m.is_empty(),
                    x => x.str().unwrap_or("").is_empty(),
                }),
                "count" => said(v.reader.count(x.int().unwrap_or(0), &eval(&a[0], v).text(), &eval(&a[1], v).text())),
                "at" => V::Text(x.held()[&*eval(&a[0], v).text()].as_str().unwrap_or("").into()),
                "ago" | "date" | "time" | "usual" | "day" | "short" => said(v.reader.moment(
                    Moment(x.int().unwrap_or(0)),
                    match m.as_str() {
                        "ago" => Look::Ago,
                        "date" => Look::Date,
                        "time" => Look::Time,
                        "day" => Look::Day,
                        "short" => Look::Short,
                        _ => Look::Usual,
                    },
                )),
                "above" => {
                    let (x, y) = (x.held(), eval(&a[0], v).held());
                    V::Bool(x["currency"] == y["currency"] && x["minor"].as_i64() > y["minor"].as_i64())
                }
                "trim" => said(x.str().unwrap_or("").trim_matches(|c: char| c.is_ascii_whitespace()).into()),
                _ => {
                    let y = eval(&a[0], v);
                    V::Bool(x.list().iter().any(|i| V::Held(i).same(&y)))
                }
            }
        }
        Expr::Concat(p) => {
            let mut s = String::new();
            for x in p {
                s.push_str(&eval(x, v).text())
            }
            said(s)
        }
        Expr::As(x, _) => eval(x, v),
        Expr::Show(x, k) => {
            let x = eval(x, v);
            match k {
                Form::Number => said(v.reader.number(x.int().unwrap_or(0))),
                Form::Moment(l) => said(v.reader.moment(Moment(x.int().unwrap_or(0)), *l)),
                Form::Money => {
                    let m = x.held();
                    said(match (m["minor"].as_i64(), m["currency"].as_str()) {
                        (Some(minor), Some(c)) => v.reader.money(&Money { minor, currency: c.into() }),
                        _ => String::new(),
                    })
                }
                Form::Encoded => said(encoded(&x.text())),
                Form::Link => {
                    let s = x.text();
                    if safe(&s) { V::Text(s) } else { V::Text("about:invalid".into()) }
                }
            }
        }
    }
}

/// As `encodeURIComponent` does, so a value cannot change the address it is put in.
pub fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// A link may only use a scheme that opens a page or starts a message. White space is dropped first, as browsers do.
pub fn safe(s: &str) -> bool {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_lowercase();
    s.split_once(':').is_none_or(|(scheme, _)| scheme.contains(['/', '?', '#']) || ["http", "https", "mailto", "tel"].contains(&scheme))
}

pub fn js(e: &Expr) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap();
    match e {
        Expr::Str(s) => q(s),
        Expr::Int(n) => n.to_string(),
        Expr::Bool(b) => b.to_string(),
        Expr::Path(p) => p.join("."),
        Expr::Not(a) => format!("!({})", js(a)),
        Expr::Cond(a, b, c) => format!("({}?{}:{})", js(a), js(b), js(c)),
        Expr::Bin(o, a, b) => format!(
            "({}{}{})",
            js(a),
            match *o {
                "==" => "===",
                "!=" => "!==",
                o => o,
            },
            js(b)
        ),
        Expr::Call(x, m, a) => match m.as_str() {
            "len" => format!("{}.length", js(x)),
            "is_empty" => format!("!{}.length", js(x)),
            "count" => format!("count({},{},{})", js(x), js(&a[0]), js(&a[1])),
            "at" => format!("({}[{}]??\"\")", js(x), js(&a[0])),
            "above" => format!("((a,b)=>a.currency===b.currency&&a.minor>b.minor)({},{})", js(x), js(&a[0])),
            "trim" => format!("trim({})", js(x)),
            _ => format!("{}.includes({})", js(x), js(&a[0])),
        },
        Expr::Concat(v) => format!("\"\"+{}", v.iter().map(js).collect::<Vec<_>>().join("+")),
        Expr::Show(x, Form::Encoded) => format!("encodeURIComponent({})", js(x)),
        Expr::As(x, _) | Expr::Show(x, _) => js(x),
    }
}
