use crate::kept;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub name: String,
    pub fields: Vec<(String, Ty)>,
    pub blank: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Ty {
    Str,
    Int,
    Bool,
    Moment,
    Money,
    View,
    Wrong,
    Enum(String, Vec<String>),
    List(Box<Ty>),
    Struct(Shape),
}

impl Ty {
    pub fn name(&self) -> String {
        match self {
            Ty::Str => "text".into(),
            Ty::Int => "integer".into(),
            Ty::Bool => "bool".into(),
            Ty::Moment => "a moment".into(),
            Ty::Money => "money".into(),
            Ty::View => "a drawn view".into(),
            Ty::Wrong => "what is wrong with a form".into(),
            Ty::Enum(n, _) => n.clone(),
            Ty::List(t) => format!("list of {}", t.name()),
            Ty::Struct(s) => s.name.clone(),
        }
    }
    pub fn prints(&self) -> bool {
        !matches!(self, Ty::List(_) | Ty::Struct(_) | Ty::Bool | Ty::View | Ty::Wrong)
    }
    pub(crate) fn blank(&self) -> Value {
        match self {
            Ty::Str | Ty::View => "".into(),
            Ty::Wrong => serde_json::json!({}),
            Ty::Int | Ty::Moment => 0.into(),
            Ty::Bool => false.into(),
            Ty::Money => serde_json::json!({"minor": 0, "currency": "AUD"}),
            Ty::Enum(_, v) => v.first().map_or("", String::as_str).into(),
            Ty::List(_) => Value::Array(vec![]),
            Ty::Struct(s) => s.blank.clone(),
        }
    }
    pub fn read(name: &str, v: &Value) -> Result<Ty, String> {
        Ok(match v {
            Value::String(s) => match s.as_str() {
                "text" => Ty::Str,
                "number" => Ty::Int,
                "bool" => Ty::Bool,
                "moment" => Ty::Moment,
                "money" => Ty::Money,
                o => return Err(format!("`{o}` is not a type")),
            },
            Value::Array(l) if l.is_empty() => return Err(format!("`{name}` needs at least one choice")),
            Value::Array(l) if l.len() == 1 => Ty::List(Box::new(Ty::read(name, &l[0])?)),
            Value::Array(l) => Ty::Enum(
                name.into(),
                l.iter().map(|x| x.as_str().map(String::from).ok_or("a choice is text".to_string())).collect::<Result<_, _>>()?,
            ),
            Value::Object(m) => {
                let fields = m.iter().map(|(k, v)| Ok((k.clone(), Ty::read(k, v)?))).collect::<Result<Vec<_>, String>>()?;
                let blank = fields.iter().map(|(k, t)| (k.clone(), t.blank())).collect::<serde_json::Map<_, _>>().into();
                Ty::Struct(Shape { name: name.into(), fields, blank })
            }
            _ => return Err(format!("`{name}` needs a type")),
        })
    }
    pub fn missing(&self, v: &Value) -> Option<String> {
        self.missing_with(v, true)
    }
    pub fn missing_now(&self, v: &Value) -> Option<String> {
        self.missing_with(v, false)
    }
    fn missing_with(&self, v: &Value, allow_later: bool) -> Option<String> {
        if self.holds_with(v, allow_later) {
            return None;
        }
        let inside = |at: String, x: Option<String>| {
            Some(match x {
                Some(p) if !p.is_empty() => {
                    if at.is_empty() {
                        p
                    } else {
                        format!("{at}.{p}")
                    }
                }
                _ => at,
            })
        };
        match (self, v) {
            (Ty::Struct(s), Value::Object(_)) => s
                .fields
                .iter()
                .find(|(n, t)| !t.holds_with(&v[n], allow_later))
                .and_then(|(n, t)| inside(n.clone(), t.missing_with(&v[n], allow_later))),
            (Ty::List(t), Value::Array(l)) => l
                .iter()
                .enumerate()
                .find(|x| !t.holds_with(x.1, allow_later))
                .and_then(|(i, x)| inside(i.to_string(), t.missing_with(x, allow_later))),
            _ => Some(String::new()),
        }
    }
    pub fn holds(&self, v: &Value) -> bool {
        self.holds_with(v, true)
    }
    fn holds_with(&self, v: &Value, allow_later: bool) -> bool {
        if matches!(self, Ty::View | Ty::Wrong) {
            return false;
        }
        if allow_later && kept::name(v).is_some() {
            return true;
        }
        match self {
            Ty::Str => v.is_string(),
            Ty::View | Ty::Wrong => false,
            Ty::Int | Ty::Moment => v.is_i64(),
            Ty::Bool => v.is_boolean(),
            Ty::Money => v.is_object() && v["minor"].is_i64() && v["currency"].is_string(),
            Ty::Enum(_, vs) => v.as_str().is_some_and(|s| vs.iter().any(|x| x == s)),
            Ty::List(t) => v.as_array().is_some_and(|l| l.iter().all(|x| t.holds_with(x, allow_later))),
            Ty::Struct(s) => v.is_object() && s.fields.iter().all(|(n, t)| t.holds_with(&v[n], allow_later)),
        }
    }
}

#[macro_export]
macro_rules! names {
    ($vis:vis enum $all:ident { $first:ident = $named:literal $(, $one:ident = $name:literal)* $(,)? }) => {
        #[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq)]
        $vis enum $all { #[default] #[serde(rename = $named)] $first $(, #[serde(rename = $name)] $one)* }
        impl $crate::Model for $all { fn ty() -> $crate::Ty { $crate::Ty::Enum(stringify!($all).into(), vec![$named.into() $(, $name.into())*]) } }
    };
}

pub trait Model {
    fn ty() -> Ty;
}
impl Model for String {
    fn ty() -> Ty {
        Ty::Str
    }
}
impl Model for &str {
    fn ty() -> Ty {
        Ty::Str
    }
}
impl Model for std::borrow::Cow<'_, str> {
    fn ty() -> Ty {
        Ty::Str
    }
}
impl Model for () {
    fn ty() -> Ty {
        Ty::Struct(Shape { name: "()".into(), fields: vec![], blank: serde_json::json!({}) })
    }
}
impl Model for bool {
    fn ty() -> Ty {
        Ty::Bool
    }
}
macro_rules! int_model {
    ($($t:ty),+) => { $(impl Model for $t { fn ty() -> Ty { Ty::Int } })+ };
}
int_model!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);
impl<T: Model> Model for Vec<T> {
    fn ty() -> Ty {
        Ty::List(Box::new(T::ty()))
    }
}
impl<T: Model> Model for std::sync::Arc<T> {
    fn ty() -> Ty {
        T::ty()
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct Moment(pub i64);
impl Model for Moment {
    fn ty() -> Ty {
        Ty::Moment
    }
}

pub mod iso {
    use super::Moment;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    pub fn text(m: Moment) -> String {
        jiff::Timestamp::from_second(m.0).unwrap_or_default().to_string()
    }
    pub fn serialize<S: Serializer>(m: &Moment, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&text(*m))
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Moment, D::Error> {
        String::deserialize(d)?.parse::<jiff::Timestamp>().map(|t| Moment(t.as_second())).map_err(D::Error::custom)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Money {
    pub minor: i64,
    pub currency: String,
}
impl Money {
    pub fn new(minor: i64, currency: impl Into<String>) -> Money {
        Money { minor, currency: currency.into() }
    }
}
impl Default for Money {
    fn default() -> Self {
        Money { minor: 0, currency: "AUD".into() }
    }
}
impl Model for Money {
    fn ty() -> Ty {
        Ty::Money
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(transparent)]
pub struct Wrong(pub BTreeMap<String, String>);
impl Model for Wrong {
    fn ty() -> Ty {
        Ty::Wrong
    }
}
impl Wrong {
    pub fn add(&mut self, field: impl Into<String>, words: impl Into<String>) {
        self.0.entry(field.into()).or_insert(words.into());
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Later<T> {
    Now(T),
    Named(String),
}
impl<T: Default> Default for Later<T> {
    fn default() -> Self {
        Later::Now(T::default())
    }
}
impl<T: Model> Model for Later<T> {
    fn ty() -> Ty {
        T::ty()
    }
}
impl<T: Serialize> Serialize for Later<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Later::Now(v) => v.serialize(s),
            Later::Named(n) => BTreeMap::from([(kept::LATER, n)]).serialize(s),
        }
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Later<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Later<T>, D::Error> {
        T::deserialize(d).map(Later::Now)
    }
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(transparent)]
pub struct View(pub(crate) String);
impl FromIterator<View> for View {
    fn from_iter<I: IntoIterator<Item = View>>(i: I) -> View {
        View(i.into_iter().map(|v| v.0).collect())
    }
}
impl View {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    #[doc(hidden)]
    pub fn kept(html: &str) -> View {
        View(html.into())
    }
}
impl From<View> for String {
    fn from(v: View) -> String {
        v.0
    }
}
impl Model for View {
    fn ty() -> Ty {
        Ty::View
    }
}
impl std::fmt::Display for View {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl<'de> Deserialize<'de> for View {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<View, D::Error> {
        serde::de::IgnoredAny::deserialize(d).map(|_| View::default())
    }
}
