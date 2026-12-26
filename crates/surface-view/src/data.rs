use crate::{Later, Moment, Money, View, Wrong, kept};
use serde_json::{Map, Value};
use std::{
  borrow::Cow,
  collections::{BTreeMap, HashMap},
  hash::BuildHasher,
  sync::Arc,
};

#[derive(Clone, Copy, Debug)]
pub enum Datum<'a> {
  Null,
  Bool(bool),
  Int(i64),
  Uint(u64),
  Float(f64),
  Str(&'a str),
  List,
  Map,
  Later(&'a str),
}

#[allow(clippy::len_without_is_empty)]
pub trait Data {
  fn datum(&self) -> Datum<'_>;
  fn len(&self) -> usize {
    0
  }
  fn index(&self, _i: usize) -> Option<&dyn Data> {
    None
  }
  fn field(&self, _name: &str) -> Option<&dyn Data> {
    None
  }
  fn each_field(&self, _f: &mut dyn FnMut(&str, &dyn Data) -> bool) {}
}

pub(crate) struct Null;
pub(crate) static NULL: Null = Null;

impl Data for Null {
  fn datum(&self) -> Datum<'_> {
    Datum::Null
  }
}

impl Data for () {
  fn datum(&self) -> Datum<'_> {
    Datum::Null
  }
}

impl Data for bool {
  fn datum(&self) -> Datum<'_> {
    Datum::Bool(*self)
  }
}

macro_rules! signed_data {
  ($($t:ty),+) => {
    $(impl Data for $t {
      fn datum(&self) -> Datum<'_> {
        Datum::Int(*self as i64)
      }
    })+
  };
}
signed_data!(i8, i16, i32, i64, isize);

macro_rules! small_unsigned_data {
  ($($t:ty),+) => {
    $(impl Data for $t {
      fn datum(&self) -> Datum<'_> {
        Datum::Int(i64::from(*self))
      }
    })+
  };
}
small_unsigned_data!(u8, u16, u32);

impl Data for u64 {
  fn datum(&self) -> Datum<'_> {
    i64::try_from(*self).map_or(Datum::Uint(*self), Datum::Int)
  }
}

impl Data for usize {
  fn datum(&self) -> Datum<'_> {
    i64::try_from(*self).map_or(Datum::Uint(*self as u64), Datum::Int)
  }
}

impl Data for f32 {
  fn datum(&self) -> Datum<'_> {
    if self.is_finite() { Datum::Float(f64::from(*self)) } else { Datum::Null }
  }
}

impl Data for f64 {
  fn datum(&self) -> Datum<'_> {
    if self.is_finite() { Datum::Float(*self) } else { Datum::Null }
  }
}

impl Data for str {
  fn datum(&self) -> Datum<'_> {
    Datum::Str(self)
  }
}

impl Data for String {
  fn datum(&self) -> Datum<'_> {
    Datum::Str(self)
  }
}

macro_rules! deref_data {
  ($($t:ty),+) => {
    $(impl<T: Data + ?Sized> Data for $t {
      fn datum(&self) -> Datum<'_> {
        (**self).datum()
      }
      fn len(&self) -> usize {
        (**self).len()
      }
      fn index(&self, i: usize) -> Option<&dyn Data> {
        (**self).index(i)
      }
      fn field(&self, name: &str) -> Option<&dyn Data> {
        (**self).field(name)
      }
      fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
        (**self).each_field(f)
      }
    })+
  };
}
deref_data!(&T, Box<T>, Arc<T>);

impl<T: Data + ToOwned + ?Sized> Data for Cow<'_, T> {
  fn datum(&self) -> Datum<'_> {
    (**self).datum()
  }
  fn len(&self) -> usize {
    (**self).len()
  }
  fn index(&self, i: usize) -> Option<&dyn Data> {
    (**self).index(i)
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    (**self).field(name)
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    (**self).each_field(f)
  }
}

impl<T: Data> Data for Option<T> {
  fn datum(&self) -> Datum<'_> {
    self.as_ref().map_or(Datum::Null, Data::datum)
  }
  fn len(&self) -> usize {
    self.as_ref().map_or(0, Data::len)
  }
  fn index(&self, i: usize) -> Option<&dyn Data> {
    self.as_ref().and_then(|v| v.index(i))
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    self.as_ref().and_then(|v| v.field(name))
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    if let Some(v) = self {
      v.each_field(f);
    }
  }
}

impl<T: Data> Data for [T] {
  fn datum(&self) -> Datum<'_> {
    Datum::List
  }
  fn len(&self) -> usize {
    self.len()
  }
  fn index(&self, i: usize) -> Option<&dyn Data> {
    self.get(i).map(|x| x as &dyn Data)
  }
}

impl<T: Data> Data for Vec<T> {
  fn datum(&self) -> Datum<'_> {
    Datum::List
  }
  fn len(&self) -> usize {
    self.len()
  }
  fn index(&self, i: usize) -> Option<&dyn Data> {
    self.get(i).map(|x| x as &dyn Data)
  }
}

impl<T: Data, const N: usize> Data for [T; N] {
  fn datum(&self) -> Datum<'_> {
    Datum::List
  }
  fn len(&self) -> usize {
    N
  }
  fn index(&self, i: usize) -> Option<&dyn Data> {
    self.get(i).map(|x| x as &dyn Data)
  }
}

impl<T: Data> Data for BTreeMap<String, T> {
  fn datum(&self) -> Datum<'_> {
    Datum::Map
  }
  fn len(&self) -> usize {
    self.len()
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    self.get(name).map(|v| v as &dyn Data)
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    for (k, v) in self {
      if !f(k, v) {
        break;
      }
    }
  }
}

impl<T: Data, S: BuildHasher> Data for HashMap<String, T, S> {
  fn datum(&self) -> Datum<'_> {
    Datum::Map
  }
  fn len(&self) -> usize {
    self.len()
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    self.get(name).map(|v| v as &dyn Data)
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    for (k, v) in self {
      if !f(k, v) {
        break;
      }
    }
  }
}

impl Data for Map<String, Value> {
  fn datum(&self) -> Datum<'_> {
    Datum::Map
  }
  fn len(&self) -> usize {
    self.len()
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    self.get(name).map(|v| v as &dyn Data)
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    for (k, v) in self {
      if !f(k, v) {
        break;
      }
    }
  }
}

impl Data for Value {
  fn datum(&self) -> Datum<'_> {
    match self {
      Value::Null => Datum::Null,
      Value::Bool(b) => Datum::Bool(*b),
      Value::Number(n) => {
        if let Some(i) = n.as_i64() {
          Datum::Int(i)
        } else if let Some(u) = n.as_u64() {
          Datum::Uint(u)
        } else if let Some(f) = n.as_f64() {
          Datum::Float(f)
        } else {
          Datum::Null
        }
      }
      Value::String(s) => Datum::Str(s),
      Value::Array(_) => Datum::List,
      Value::Object(_) => kept::name(self).map_or(Datum::Map, Datum::Later),
    }
  }
  fn len(&self) -> usize {
    match self {
      Value::Array(l) => l.len(),
      Value::Object(m) if kept::name(self).is_none() => m.len(),
      _ => 0,
    }
  }
  fn index(&self, i: usize) -> Option<&dyn Data> {
    match self {
      Value::Array(l) => l.get(i).map(|x| x as &dyn Data),
      _ => None,
    }
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    match self {
      Value::Object(m) if kept::name(self).is_none() => m.get(name).map(|x| x as &dyn Data),
      _ => None,
    }
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    if let Value::Object(m) = self
      && kept::name(self).is_none()
    {
      for (k, v) in m {
        if !f(k, v) {
          break;
        }
      }
    }
  }
}

impl Data for Moment {
  fn datum(&self) -> Datum<'_> {
    Datum::Int(self.0)
  }
}

impl Data for View {
  fn datum(&self) -> Datum<'_> {
    Datum::Str(&self.0)
  }
}

impl Data for Wrong {
  fn datum(&self) -> Datum<'_> {
    self.0.datum()
  }
  fn len(&self) -> usize {
    self.0.len()
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    self.0.field(name)
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    self.0.each_field(f)
  }
}

impl Data for Money {
  fn datum(&self) -> Datum<'_> {
    Datum::Map
  }
  fn len(&self) -> usize {
    2
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    match name {
      "currency" => Some(&self.currency),
      "minor" => Some(&self.minor),
      _ => None,
    }
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    if f("currency", &self.currency) {
      let _ = f("minor", &self.minor);
    }
  }
}

impl<T: Data> Data for Later<T> {
  fn datum(&self) -> Datum<'_> {
    match self {
      Later::Now(v) => v.datum(),
      Later::Named(n) => Datum::Later(n),
    }
  }
  fn len(&self) -> usize {
    match self {
      Later::Now(v) => v.len(),
      Later::Named(_) => 0,
    }
  }
  fn index(&self, i: usize) -> Option<&dyn Data> {
    match self {
      Later::Now(v) => v.index(i),
      Later::Named(_) => None,
    }
  }
  fn field(&self, name: &str) -> Option<&dyn Data> {
    match self {
      Later::Now(v) => v.field(name),
      Later::Named(_) => None,
    }
  }
  fn each_field(&self, f: &mut dyn FnMut(&str, &dyn Data) -> bool) {
    if let Later::Now(v) = self {
      v.each_field(f);
    }
  }
}

pub(crate) fn to_value(x: &dyn Data) -> Value {
  match x.datum() {
    Datum::Null => Value::Null,
    Datum::Bool(b) => Value::Bool(b),
    Datum::Int(n) => Value::from(n),
    Datum::Uint(n) => Value::from(n),
    Datum::Float(f) => serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number),
    Datum::Str(s) => Value::String(s.into()),
    Datum::List => Value::Array((0..x.len()).filter_map(|i| x.index(i).map(to_value)).collect()),
    Datum::Map => {
      let mut m = Map::new();
      x.each_field(&mut |k, v| {
        m.insert(k.into(), to_value(v));
        true
      });
      Value::Object(m)
    }
    Datum::Later(n) => {
      let mut m = Map::new();
      m.insert(kept::LATER.into(), Value::String(n.into()));
      Value::Object(m)
    }
  }
}
