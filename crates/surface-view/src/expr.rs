mod fold;
mod js;
mod syntax;
mod types;

pub use fold::{fold, subst};
pub use js::js;
pub use syntax::{R, parse, parse_act};
#[cfg(feature = "check")]
pub(crate) use types::on_the_server;
pub use types::{Env, roots};

use crate::{
    Moment, Money, Ty,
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

impl Expr {
    fn inside<'e>(&'e self, f: &mut dyn FnMut(&'e Expr)) {
        match self {
            Expr::Str(_) | Expr::Int(_) | Expr::Bool(_) | Expr::Path(_) => {}
            Expr::Not(a) | Expr::As(a, _) | Expr::Show(a, _) => f(a),
            Expr::Bin(_, a, b) => {
                f(a);
                f(b)
            }
            Expr::Cond(a, b, c) => {
                f(a);
                f(b);
                f(c)
            }
            Expr::Call(a, _, v) => {
                f(a);
                v.iter().for_each(f)
            }
            Expr::Concat(v) => v.iter().for_each(f),
        }
    }
    pub fn walk<'e>(&'e self, f: &mut dyn FnMut(&'e Expr)) {
        f(self);
        self.inside(&mut |e| e.walk(f))
    }
    pub fn any(&self, is: impl Fn(&Expr) -> bool) -> bool {
        let mut found = false;
        self.walk(&mut |e| found |= is(e));
        found
    }
}

const OPS: [&str; 18] = ["==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "?", ":", "+", "-", "(", ")", ".", ",", "="];
fn op<'d, D: serde::Deserializer<'d>>(d: D) -> Result<&'static str, D::Error> {
    let s = <String as serde::Deserialize>::deserialize(d)?;
    OPS.into_iter().find(|o| *o == s).ok_or_else(|| serde::de::Error::custom(format!("`{s}` is not an operator")))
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
                "above" => {
                    let (x, y) = (x.held(), eval(&a[0], v).held());
                    V::Bool(x["currency"] == y["currency"] && x["minor"].as_i64() > y["minor"].as_i64())
                }
                "trim" => said(x.str().unwrap_or("").trim_matches(|c: char| c.is_ascii_whitespace()).into()),
                "contains" => {
                    let y = eval(&a[0], v);
                    V::Bool(x.list().iter().any(|i| V::Held(i).same(&y)))
                }
                m => Look::named(m).map_or(V::Held(&NONE), |look| said(v.reader.moment(Moment(x.int().unwrap_or(0)), look))),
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

pub fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub fn safe(s: &str) -> bool {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_lowercase();
    s.split_once(':').is_none_or(|(scheme, _)| scheme.contains(['/', '?', '#']) || ["http", "https", "mailto", "tel"].contains(&scheme))
}
