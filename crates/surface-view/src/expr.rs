#[cfg(feature = "check")]
mod fold;
#[cfg(feature = "check")]
mod js;
#[cfg(feature = "check")]
mod syntax;
#[cfg(feature = "check")]
mod types;

#[cfg(feature = "check")]
pub use fold::{fold, subst};
#[cfg(feature = "check")]
pub(crate) use js::Js;
#[cfg(feature = "check")]
#[cfg(feature = "check")]
pub use syntax::{R, parse, parse_act};
#[cfg(feature = "check")]
pub use types::Env;
#[cfg(feature = "check")]
pub(crate) use types::on_the_server;

use crate::{
  Moment, Ty,
  reader::{Look, Reader},
  render::{esc, esc_tail},
};
use serde_json::Value;
use std::{borrow::Cow, collections::HashMap, fmt::Write as _};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BinOp {
  Or,
  And,
  Eq,
  Ne,
  Le,
  Ge,
  Lt,
  Gt,
  Add,
  Sub,
}
impl BinOp {
  #[cfg(feature = "check")]
  pub(crate) fn from_token(s: &str) -> Option<BinOp> {
    Some(match s {
      "||" => BinOp::Or,
      "&&" => BinOp::And,
      "==" => BinOp::Eq,
      "!=" => BinOp::Ne,
      "<=" => BinOp::Le,
      ">=" => BinOp::Ge,
      "<" => BinOp::Lt,
      ">" => BinOp::Gt,
      "+" => BinOp::Add,
      "-" => BinOp::Sub,
      _ => return None,
    })
  }
  #[cfg(feature = "check")]
  pub(crate) fn js(self) -> &'static str {
    match self {
      BinOp::Or => "||",
      BinOp::And => "&&",
      BinOp::Eq => "===",
      BinOp::Ne => "!==",
      BinOp::Le => "<=",
      BinOp::Ge => ">=",
      BinOp::Lt => "<",
      BinOp::Gt => ">",
      BinOp::Add => "+",
      BinOp::Sub => "-",
    }
  }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Expr {
  Str(String),
  Int(i64),
  Bool(bool),
  Path(Vec<String>),
  Not(Box<Expr>),
  Bin(BinOp, Box<Expr>, Box<Expr>),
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
  Srcset,
  Encoded,
}

#[cfg(feature = "check")]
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
  #[cfg(feature = "check")]
  pub(crate) fn size(&self) -> usize {
    let mut n = 0;
    self.walk(&mut |e| n += 1 + if let Expr::Str(s) = e { s.len() / 16 } else { 0 });
    n
  }
  #[cfg(feature = "check")]
  pub fn roots(&self) -> Vec<&str> {
    let mut out = vec![];
    self.walk(&mut |e| {
      if let Expr::Path(p) = e {
        out.push(p[0].as_str())
      }
    });
    out
  }
}

pub struct Vars<'a> {
  pub names: Vec<(&'a str, &'a Value)>,
  pub reader: &'a Reader,
  pub(crate) known: Option<&'a HashMap<&'a str, Value>>,
}
impl<'a> Vars<'a> {
  pub(crate) fn lookup(&self, name: &str) -> &'a Value {
    self.names.iter().rev().find(|x| x.0 == name).map_or(&NONE, |x| x.1)
  }
  pub(crate) fn resolve(&self, x: &'a Value) -> &'a Value {
    if let Some(known) = self.known
      && let Some(n) = crate::kept::name(x)
    {
      known.get(n).unwrap_or(&NONE)
    } else {
      x
    }
  }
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
      let mut x = v.resolve(v.lookup(&p[0]));
      for f in &p[1..] {
        x = v.resolve(&x[f.as_str()]);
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
      match o {
        BinOp::And if !l.yes() => return V::Bool(false),
        BinOp::Or if l.yes() => return V::Bool(true),
        _ => {}
      }
      let r = eval(b, v);
      match o {
        BinOp::And | BinOp::Or => return r,
        BinOp::Eq => return V::Bool(l.same(&r)),
        BinOp::Ne => return V::Bool(!l.same(&r)),
        BinOp::Add if l.str().is_some() => return said(l.text().into_owned() + &r.text()),
        _ => {}
      }
      let (l, r) = (l.int().unwrap_or(0), r.int().unwrap_or(0));
      match o {
        BinOp::Add => V::Int(l.saturating_add(r)),
        BinOp::Sub => V::Int(l.saturating_sub(r)),
        BinOp::Lt => V::Bool(l < r),
        BinOp::Gt => V::Bool(l > r),
        BinOp::Le => V::Bool(l <= r),
        BinOp::Ge => V::Bool(l >= r),
        BinOp::Or | BinOp::And | BinOp::Eq | BinOp::Ne => unreachable!(),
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
        "at" => V::Text(v.resolve(&x.held()[&*eval(&a[0], v).text()]).as_str().unwrap_or("").into()),
        "above" => {
          let (x, y) = (x.held(), eval(&a[0], v).held());
          V::Bool(
            v.resolve(&x["currency"]) == v.resolve(&y["currency"]) && v.resolve(&x["minor"]).as_i64() > v.resolve(&y["minor"]).as_i64(),
          )
        }
        "trim" => match x {
          V::Held(Value::String(s)) => V::Text(Cow::Borrowed(s.trim_ascii())),
          V::Text(Cow::Borrowed(s)) => V::Text(Cow::Borrowed(s.trim_ascii())),
          V::Text(Cow::Owned(s)) => {
            let t = s.trim_ascii();
            V::Text(Cow::Owned(if t.len() == s.len() { s } else { t.into() }))
          }
          _ => V::Text(Cow::Borrowed("")),
        },
        "contains" => {
          let y = eval(&a[0], v);
          V::Bool(x.list().iter().any(|i| V::Held(v.resolve(i)).same(&y)))
        }
        m => Look::named(m).map_or(V::Held(&NONE), |look| said(v.reader.moment(Moment(x.int().unwrap_or(0)), look))),
      }
    }
    Expr::Concat(p) => {
      let mut s = String::new();
      for x in p {
        write_expr(x, v, &mut s, false);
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
          let mut o = String::new();
          if let (Some(minor), Some(c)) = (v.resolve(&m["minor"]).as_i64(), v.resolve(&m["currency"]).as_str()) {
            v.reader.write_money(minor, c, &mut o);
          }
          said(o)
        }
        Form::Encoded => said(encoded(&x.text())),
        Form::Link => {
          let s = x.text();
          if safe(&s) { V::Text(s) } else { V::Text("about:invalid".into()) }
        }
        Form::Srcset => {
          let s = x.text();
          if safe_srcset(&s) { V::Text(s) } else { V::Text("about:invalid".into()) }
        }
      }
    }
  }
}

fn write_val(x: V<'_>, o: &mut String, html: bool) {
  match x {
    V::Text(s) => {
      if html {
        esc(&s, o);
      } else {
        o.push_str(&s);
      }
    }
    V::Held(Value::String(s)) => {
      if html {
        esc(s, o);
      } else {
        o.push_str(s);
      }
    }
    V::Held(Value::Null) => {}
    V::Held(Value::Number(n)) => {
      let _ = write!(o, "{n}");
    }
    V::Held(&Value::Bool(b)) | V::Bool(b) => o.push_str(if b { "true" } else { "false" }),
    V::Int(n) => {
      let _ = write!(o, "{n}");
    }
    V::Held(other) => {
      let s = other.to_string();
      if html {
        esc(&s, o);
      } else {
        o.push_str(&s);
      }
    }
  }
}

pub(crate) fn write_expr(e: &Expr, v: &Vars<'_>, o: &mut String, html: bool) {
  match e {
    Expr::Str(s) => {
      if html {
        esc(s, o);
      } else {
        o.push_str(s);
      }
    }
    Expr::Int(n) => {
      let _ = write!(o, "{n}");
    }
    Expr::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
    Expr::Concat(p) => {
      for x in p {
        write_expr(x, v, o, html);
      }
    }
    Expr::As(x, _) => write_expr(x, v, o, html),
    Expr::Cond(c, a, b) => write_expr(if eval(c, v).yes() { a } else { b }, v, o, html),
    Expr::Call(x, m, a) if m == "count" => {
      let n = eval(x, v).int().unwrap_or(0);
      v.reader.write_number(n, o);
      o.push(' ');
      write_expr(if n == 1 { &a[0] } else { &a[1] }, v, o, html);
    }
    Expr::Call(x, m, _) if Look::named(m).is_some() => {
      v.reader.write_moment(Moment(eval(x, v).int().unwrap_or(0)), Look::named(m).unwrap(), o);
    }
    Expr::Show(x, k) => match k {
      Form::Number => v.reader.write_number(eval(x, v).int().unwrap_or(0), o),
      Form::Moment(l) => v.reader.write_moment(Moment(eval(x, v).int().unwrap_or(0)), *l, o),
      Form::Money => {
        let x = eval(x, v);
        let m = x.held();
        if let (Some(minor), Some(c)) = (v.resolve(&m["minor"]).as_i64(), v.resolve(&m["currency"]).as_str()) {
          let start = o.len();
          v.reader.write_money(minor, c, o);
          if html {
            esc_tail(o, start);
          }
        }
      }
      Form::Encoded => match eval(x, v) {
        V::Text(s) => write_encoded(&s, o),
        V::Held(Value::String(s)) => write_encoded(s, o),
        V::Held(Value::Null) => {}
        V::Int(n) => {
          let _ = write!(o, "{n}");
        }
        V::Held(Value::Number(n)) if n.as_i64().is_some() => {
          let _ = write!(o, "{n}");
        }
        V::Bool(b) | V::Held(&Value::Bool(b)) => o.push_str(if b { "true" } else { "false" }),
        other => write_encoded(&other.text(), o),
      },
      Form::Link | Form::Srcset => {
        let start = o.len();
        write_expr(x, v, o, false);
        let ok = if matches!(k, Form::Link) { safe(&o[start..]) } else { safe_srcset(&o[start..]) };
        if !ok {
          o.truncate(start);
          o.push_str("about:invalid");
        } else if html {
          esc_tail(o, start);
        }
      }
    },
    _ => write_val(eval(e, v), o, html),
  }
}

pub(crate) fn write_encoded(s: &str, o: &mut String) {
  const HEX: &[u8; 16] = b"0123456789ABCDEF";
  o.reserve(s.len());
  let mut from = 0;
  for (i, b) in s.bytes().enumerate() {
    if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
      continue;
    }
    if from < i {
      o.push_str(&s[from..i]);
    }
    o.push('%');
    o.push(HEX[(b >> 4) as usize] as char);
    o.push(HEX[(b & 0xf) as usize] as char);
    from = i + 1;
  }
  if from < s.len() {
    o.push_str(&s[from..]);
  }
}

pub fn encoded(s: &str) -> String {
  let mut o = String::with_capacity(s.len());
  write_encoded(s, &mut o);
  o
}

pub fn safe(s: &str) -> bool {
  let mut buf = [0u8; 7];
  let mut len = 0usize;
  let mut first = '\0';
  for (i, c) in s.chars().filter(|c| !c.is_whitespace() && !c.is_control()).enumerate() {
    if i == 0 {
      first = c;
      match c {
        '\\' => return false,
        '/' => continue,
        '?' | '#' => return true,
        _ => {}
      }
    } else if first == '/' {
      return !matches!(c, '/' | '\\');
    }
    if c == ':' {
      return matches!(&buf[..len], b"http" | b"https" | b"mailto" | b"tel");
    }
    if matches!(c, '/' | '?' | '#') {
      return true;
    }
    if len < buf.len() {
      buf[len] = if c.is_ascii() { (c as u8).to_ascii_lowercase() } else { 0 };
      len += 1;
    }
  }
  true
}

pub fn safe_srcset(s: &str) -> bool {
  s.split(',').all(|part| {
    let mut toks = part.split_ascii_whitespace();
    let Some(url) = toks.next() else { return true };
    if !safe(url) {
      return false;
    }
    match (toks.next(), toks.next()) {
      (None, _) => true,
      (Some(d), None) => {
        let Some(num) = d.strip_suffix(['w', 'x']) else { return false };
        !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit() || b == b'.')
      }
      (Some(_), Some(_)) => false,
    }
  })
}
