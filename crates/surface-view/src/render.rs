use crate::{
  Data, Datum, View,
  expr::{Expr, V, Vars, eval, write_expr},
  ir::{Ir, Kind, Plan, Tag, VOID},
  kept::{self, Piece},
  reader::Reader,
};
use serde_json::Value;
use std::{
  borrow::Cow,
  collections::{BTreeMap, HashMap},
  fmt, io,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;
impl fmt::Display for Stopped {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("view rendering exceeded its work limit")
  }
}
impl std::error::Error for Stopped {}

pub(crate) struct Out<'p> {
  pub(crate) markdown: bool,
  pub(crate) name: &'p str,
  pub(crate) o: String,
  pub(crate) left: u64,
  pub(crate) spent: usize,
  pub(crate) kept: Option<Vec<Piece>>,
  pub(crate) in_row: bool,
}
type R = Result<(), Stopped>;

pub(crate) fn esc(s: &str, o: &mut String) {
  let mut from = 0;
  for (i, b) in s.bytes().enumerate() {
    let to = match b {
      b'&' => "&amp;",
      b'<' => "&lt;",
      b'>' => "&gt;",
      b'"' => "&quot;",
      _ => continue,
    };
    o.push_str(&s[from..i]);
    o.push_str(to);
    from = i + 1;
  }
  o.push_str(&s[from..]);
}
pub(crate) fn esc_tail(o: &mut String, start: usize) {
  if o.as_bytes()[start..].iter().any(|&b| matches!(b, b'&' | b'<' | b'>' | b'"')) {
    let raw = o.split_off(start);
    esc(&raw, o);
  }
}
fn mark_esc(s: &str, o: &mut String) {
  for c in s.chars() {
    if "\\`*_[]<>#|!".contains(c) {
      o.push('\\')
    }
    o.push(if c.is_control() { ' ' } else { c })
  }
}
pub(crate) fn attr(n: &str, x: &str, o: &mut String) {
  o.push(' ');
  o.push_str(n);
  if !x.is_empty() {
    o.push_str("=\"");
    esc(x, o);
    o.push('"')
  }
}
pub(crate) fn word_bool(n: &str) -> bool {
  n.starts_with("aria-") || n.starts_with("data-") || matches!(n, "draggable" | "spellcheck")
}
fn put(n: &str, e: &Expr, v: &Vars<'_>, o: &mut String) {
  if matches!(e, Expr::Concat(_) | Expr::Show(..)) {
    let before = o.len();
    o.push(' ');
    o.push_str(n);
    o.push_str("=\"");
    let start = o.len();
    write_expr(e, v, o, true);
    if o.len() > start {
      o.push('"');
    } else if n.starts_with("data-") || matches!(n, "value" | "alt") {
      o.truncate(start - 2);
    } else {
      o.truncate(before);
    }
    return;
  }
  let x = eval(e, v);
  match x.flag() {
    Some(b) if word_bool(n) => attr(n, if b { "true" } else { "false" }, o),
    Some(false) => {}
    Some(true) => attr(n, "", o),
    None => match x.whole() {
      Some(i) => {
        o.push(' ');
        o.push_str(n);
        o.push_str("=\"");
        crate::reader::push_i128(i, o);
        o.push('"');
      }
      None => {
        let s = x.text();
        if !s.is_empty() || n.starts_with("data-") || matches!(n, "value" | "alt") {
          attr(n, &s, o)
        }
      }
    },
  }
}

pub(crate) fn cap(ir: &[Ir]) -> usize {
  fn sum(ns: &[Ir], acc: &mut usize) {
    for n in ns {
      if *acc >= 32 * 1024 {
        return;
      }
      match n {
        Ir::Raw(s) | Ir::Text(s) => *acc = acc.saturating_add(s.len()),
        Ir::El(t) => {
          let before = *acc;
          *acc = acc.saturating_add(16);
          sum(&t.kids, acc);
          if t.each.is_some() {
            *acc = acc.saturating_add(acc.saturating_sub(before).saturating_mul(3));
          }
        }
        Ir::Group(_, each, kids) => {
          let before = *acc;
          sum(kids, acc);
          if each.is_some() {
            *acc = acc.saturating_add(acc.saturating_sub(before).saturating_mul(3));
          }
        }
        Ir::Print(_) | Ir::Drawn(_) | Ir::Attr(..) => *acc = acc.saturating_add(16),
      }
    }
  }
  let mut acc = 0;
  sum(ir, &mut acc);
  acc.clamp(256, 32 * 1024)
}

struct JsonScript<'a>(&'a mut String);
impl io::Write for JsonScript<'_> {
  fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
    let s = std::str::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut from = 0;
    for (i, b) in buf.iter().enumerate() {
      if *b == b'<' {
        self.0.push_str(&s[from..i]);
        self.0.push_str("\\u003c");
        from = i + 1;
      }
    }
    self.0.push_str(&s[from..]);
    Ok(buf.len())
  }
  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

pub(crate) struct Resolved<'a>(pub(crate) &'a dyn Data, pub(crate) Option<&'a HashMap<&'a str, Value>>);
impl serde::Serialize for Resolved<'_> {
  fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
    match self.0.datum() {
      Datum::Null => s.serialize_unit(),
      Datum::Bool(b) => s.serialize_bool(b),
      Datum::Int(n) => s.serialize_i64(n),
      Datum::Uint(n) => s.serialize_u64(n),
      Datum::Float(f) => s.serialize_f64(f),
      Datum::Str(t) => s.serialize_str(t),
      Datum::Later(n) => {
        if let Some(known) = self.1 {
          known.get(n).unwrap_or(&Value::Null).serialize(s)
        } else {
          use serde::ser::SerializeMap;
          let mut map = s.serialize_map(Some(1))?;
          map.serialize_entry(kept::LATER, n)?;
          map.end()
        }
      }
      Datum::List => {
        use serde::ser::SerializeSeq;
        let len = self.0.len();
        let mut seq = s.serialize_seq(Some(len))?;
        for i in 0..len {
          if let Some(x) = self.0.index(i) {
            seq.serialize_element(&Resolved(x, self.1))?;
          }
        }
        seq.end()
      }
      Datum::Map => {
        use serde::ser::SerializeMap;
        let mut map = s.serialize_map(Some(self.0.len()))?;
        let mut err = None;
        self.0.each_field(&mut |k, v| {
          if let Err(e) = map.serialize_entry(k, &Resolved(v, self.1)) {
            err = Some(e);
            false
          } else {
            true
          }
        });
        if let Some(e) = err {
          return Err(e);
        }
        map.end()
      }
    }
  }
}

pub fn render(p: &Plan, model: &(impl Data + ?Sized), reader: &Reader) -> String {
  if let [Ir::Raw(s)] = p.ir.as_slice() {
    return s.clone();
  }
  within_dyn(p, &model, reader, u64::MAX).unwrap_or_default()
}

pub fn draw(p: &Plan, model: &(impl Data + ?Sized), reader: &Reader) -> View {
  View(render(p, model, reader))
}

pub fn draw_many<T: Data>(p: &Plan, items: impl IntoIterator<Item = T>, reader: &Reader) -> View {
  let mut it = items.into_iter();
  let Some(first) = it.next() else { return View(String::new()) };
  let (low, _) = it.size_hint();
  let cap_each = *p.cap.get_or_init(|| cap(&p.ir));
  let mut out = Out {
    markdown: p.markdown,
    name: &p.name,
    o: String::with_capacity(cap_each.saturating_mul(low.saturating_add(1)).min(4 * 1024 * 1024)),
    left: u64::MAX,
    spent: 0,
    kept: None,
    in_row: false,
  };
  let mut v = Vars { root: &first, locals: Vec::new(), reader, known: None };
  let _ = out.all(&p.ir, &mut v, false);
  if low > 0 {
    let row = out.o.len();
    if row > 0 {
      out.o.reserve(row.saturating_mul(low).min(4 * 1024 * 1024));
    }
  }
  for item in it {
    let mut v = Vars { root: &item, locals: Vec::new(), reader, known: None };
    let _ = out.all(&p.ir, &mut v, false);
  }
  View(out.o)
}

pub fn within(p: &Plan, model: &(impl Data + ?Sized), reader: &Reader, work: u64) -> Result<String, Stopped> {
  if let [Ir::Raw(s)] = p.ir.as_slice() {
    let cost = 1 + (s.len() as u64 / 16);
    if work != u64::MAX && cost > work {
      return Err(Stopped);
    }
    return Ok(s.clone());
  }
  within_dyn(p, &model, reader, work)
}

fn within_dyn(p: &Plan, model: &dyn Data, reader: &Reader, work: u64) -> Result<String, Stopped> {
  let mut v = Vars { root: model, locals: Vec::new(), reader, known: None };
  let init = *p.cap.get_or_init(|| cap(&p.ir));
  let mut out =
    Out { markdown: p.markdown, name: &p.name, o: String::with_capacity(init), left: work, spent: 0, kept: None, in_row: false };
  out.all(&p.ir, &mut v, false)?;
  Ok(out.o)
}

impl Out<'_> {
  #[inline]
  fn spend(&mut self) -> R {
    if self.left == u64::MAX {
      return Ok(());
    }
    let grown = self.o.len().saturating_sub(self.spent) as u64 / 16;
    self.spent = self.o.len();
    self.left = self.left.checked_sub(1 + grown).ok_or(Stopped)?;
    Ok(())
  }
  pub(crate) fn all<'a>(&mut self, ns: &'a [Ir], v: &mut Vars<'a>, blank: bool) -> R {
    ns.iter().try_for_each(|n| self.node(n, v, blank))
  }
  fn node<'a>(&mut self, n: &'a Ir, v: &mut Vars<'a>, blank: bool) -> R {
    self.spend()?;
    if let Some(pieces) = &mut self.kept
      && kept::waits(n, v)
    {
      kept::set_aside(pieces, &mut self.o, n, v, blank);
      return Ok(());
    }
    match n {
      Ir::Raw(t) => self.o.push_str(t),
      Ir::Attr(n, e) => put(n, e, v, &mut self.o),
      Ir::Text(t) if self.markdown => self.o.push_str(t),
      Ir::Text(t) => esc(t, &mut self.o),
      Ir::Print(e) if self.markdown => mark_esc(&eval(e, v).text(), &mut self.o),
      Ir::Print(e) => write_expr(e, v, &mut self.o, true),
      Ir::Drawn(e) => write_expr(e, v, &mut self.o, false),
      Ir::El(t) => return self.tag(t, v, blank),
      Ir::Group(when, each, kids) => {
        if when.as_ref().is_some_and(|w| !eval(w, v).yes()) {
          return Ok(());
        }
        let Some((n, e)) = each else { return self.all(kids, v, blank) };
        let at = v.locals.len();
        let list = eval(e, v).held();
        if matches!(list.datum(), Datum::List) {
          let len = list.len();
          for i in 0..len {
            let Some(x) = list.index(i) else { continue };
            let start = self.o.len();
            v.locals.push((n.as_str(), v.resolve(x)));
            self.spend()?;
            self.all(kids, v, blank)?;
            v.locals.truncate(at);
            if i == 0 && len > 8 {
              let row = self.o.len().saturating_sub(start);
              if row > 0 {
                self.o.reserve(row.saturating_mul(len - 1).min(4 * 1024 * 1024));
              }
            }
          }
        }
      }
    }
    Ok(())
  }
  fn mark<'a>(&mut self, t: &'a Tag, id: usize, v: &mut Vars<'a>, blank: bool) -> R {
    self.o.push_str("<template data-l=\"");
    crate::reader::push_u64(id as u64, &mut self.o);
    self.o.push_str("\">");
    if blank || !self.in_row {
      self.body(t, v, true)?
    }
    self.o.push_str("</template>");
    Ok(())
  }
  fn tag<'a>(&mut self, t: &'a Tag, v: &mut Vars<'a>, blank: bool) -> R {
    if let Some((e, id)) = &t.when {
      if let Some(id) = id {
        self.mark(t, *id, v, blank)?;
        if blank {
          return Ok(());
        }
      }
      if !eval(e, v).yes() {
        return Ok(());
      }
    }
    let Some((n, e, id)) = &t.each else { return self.body(t, v, blank) };
    if let Some(id) = id {
      self.mark(t, *id, v, blank)?;
      if blank {
        return Ok(());
      }
    }
    let at = v.locals.len();
    let was_in_row = self.in_row;
    if id.is_some() {
      self.in_row = true;
    }
    let list = eval(e, v).held();
    if matches!(list.datum(), Datum::List) {
      let len = list.len();
      for i in 0..len {
        let Some(x) = list.index(i) else { continue };
        let start = self.o.len();
        v.locals.push((n.as_str(), v.resolve(x)));
        let res = self.spend().and_then(|()| self.body(t, v, blank));
        v.locals.truncate(at);
        if res.is_err() {
          self.in_row = was_in_row;
          return res;
        }
        if i == 0 && len > 8 {
          let row = self.o.len().saturating_sub(start);
          if row > 0 {
            self.o.reserve(row.saturating_mul(len - 1).min(4 * 1024 * 1024));
          }
        }
      }
    }
    self.in_row = was_in_row;
    Ok(())
  }
  fn body<'a>(&mut self, t: &'a Tag, v: &mut Vars<'a>, blank: bool) -> R {
    let o = &mut self.o;
    o.push('<');
    o.push_str(&t.tag);
    if t.root.is_some() {
      attr("data-live", self.name, o)
    }
    if !t.islands.is_empty() {
      attr("data-island", &t.islands.join(" "), o)
    }
    if t.idle {
      attr("data-load", "idle", o)
    }
    if !t.parts.is_empty() {
      o.push_str(" data-l=\"");
      for (i, id) in t.parts.iter().enumerate() {
        if i > 0 {
          o.push(' ');
        }
        crate::reader::push_u64(*id as u64, o);
      }
      o.push('"');
    }
    for (n, x) in &t.plain {
      attr(n, x.as_deref().unwrap_or(""), o)
    }
    for (n, e, live) in &t.attrs {
      if let Some(pieces) = &mut self.kept
        && kept::later(e, v)
      {
        kept::set_aside(pieces, o, &Ir::Attr(n.clone(), e.clone()), v, blank)
      } else if !(*live && blank) {
        put(n, e, v, o)
      }
    }
    let own = || -> Cow<'_, str> {
      t.plain
        .iter()
        .find(|a| a.0 == "value")
        .and_then(|a| a.1.as_deref().map(Cow::from))
        .or_else(|| t.attrs.iter().find(|a| a.0 == "value").map(|a| eval(&a.1, v).text()))
        .unwrap_or_default()
    };
    let mut area = None;
    if let Some((e, k, live)) = &t.bind
      && !(*live && blank)
      && matches!(e, Expr::Path(p) if v.has(&p[0]))
    {
      let x = eval(e, v);
      match k {
        Kind::Text | Kind::Int if t.tag == "textarea" => area = Some(x.text()),
        Kind::Text | Kind::Int => match x.whole() {
          Some(i) => {
            o.push_str(" value=\"");
            crate::reader::push_i128(i, o);
            o.push('"');
          }
          None => attr("value", &x.text(), o),
        },
        Kind::Check => {
          if x.yes() {
            attr("checked", "", o)
          }
        }
        Kind::Member => {
          let own = own();
          let list = x.held();
          if matches!(list.datum(), Datum::List)
            && (0..list.len()).any(|i| list.index(i).is_some_and(|item| V::Held(v.resolve(item)).text() == own))
          {
            attr("checked", "", o)
          }
        }
        Kind::Choice => {
          if x.text() == own() {
            attr("checked", "", o)
          }
        }
        Kind::Pick => {
          if t.tag == "option" && x.text() == own() {
            attr("selected", "", o)
          }
        }
      }
    }
    o.push('>');
    if VOID.contains(&t.tag.as_str()) {
      return Ok(());
    }
    if let Some(names) = &t.root {
      let m: BTreeMap<&str, Resolved<'_>> = names.iter().map(|n| (n.as_str(), Resolved(v.lookup(n), v.known))).collect();
      o.push_str("<script type=\"application/json\">");
      let _ = serde_json::to_writer(JsonScript(o), &m);
      o.push_str("</script>");
    }
    if let Some(a) = area {
      if a.starts_with('\n') {
        o.push('\n')
      }
      esc(&a, o)
    }
    if let Some(e) = &t.live_text
      && !blank
    {
      write_expr(e, v, o, true)
    }
    self.all(&t.kids, v, blank)?;
    self.o.push_str("</");
    self.o.push_str(&t.tag);
    self.o.push('>');
    Ok(())
  }
}
