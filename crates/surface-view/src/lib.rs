#![deny(unreachable_pub)]

#[cfg(feature = "check")]
mod acts;
#[cfg(feature = "check")]
pub mod css;
pub mod expr;
pub mod form;
#[cfg(feature = "check")]
pub mod html;
pub mod ir;
pub mod kept;
#[cfg(feature = "check")]
pub mod parts;
#[cfg(feature = "check")]
pub mod plan;
pub mod reader;
pub mod render;
#[cfg(feature = "check")]
pub mod script;

use serde::{Deserialize, Serialize};
#[doc(hidden)]
pub use serde_json;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub struct File {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub over: Option<PathBuf>,
}

#[derive(Default)]
pub struct Files(pub BTreeMap<String, File>);

/// The version of the view language this reads. A theme names the one it was written in, so an older theme can still be read as it was meant.
pub const LANGUAGE: u64 = 1;

/// The typefaces, which a later source replaces whole.
pub const FACES: &str = "faces.css";
pub const LAYERED: [&str; 3] = ["reset.css", "tokens.css", "base.css"];

impl Files {
    pub fn load(dirs: &[PathBuf]) -> Result<Files, Vec<Fault>> {
        fn walk(dir: &Path, out: &mut Files, bad: &mut Vec<Fault>) {
            let mut found: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
            found.sort();
            for p in found {
                if p.is_dir() {
                    walk(&p, out, bad);
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                if let Some(was) = out.0.get(&name) {
                    bad.push(Fault::new(
                        &name,
                        Pos::START,
                        "name",
                        format!("the name is already taken by {}", was.path.display()),
                        Some("rename one of them".into()),
                    ));
                    continue;
                }
                let bytes = std::fs::read(&p).unwrap_or_default();
                out.0.insert(name, File { path: p, bytes, over: None });
            }
        }
        let (mut out, mut bad) = (Files::default(), vec![]);
        for d in dirs {
            let mut next = Files::default();
            walk(d, &mut next, &mut bad);
            out.put(next);
        }
        if bad.is_empty() { Ok(out) } else { Err(bad) }
    }
    /// Files that never were on disk, such as a theme read from a database.
    pub fn given(all: impl IntoIterator<Item = (String, String)>) -> Files {
        Files(all.into_iter().map(|(n, t)| (n.clone(), File { path: n.into(), bytes: t.into_bytes(), over: None })).collect())
    }
    pub fn put(&mut self, next: Files) {
        let layer = self.0.keys().filter(|n| n.contains(':')).count();
        for (n, mut f) in next.0 {
            if LAYERED.contains(&n.as_str()) && self.0.contains_key(&n) {
                self.0.insert(format!("{layer:03}:{n}"), f);
                continue;
            }
            if n == "icons.svg"
                && let Some(was) = self.0.get(&n)
            {
                f.bytes = symbols(&String::from_utf8_lossy(&was.bytes), &String::from_utf8_lossy(&f.bytes)).into_bytes()
            }
            if n.ends_with(".view.html")
                && let Some(at) = self.0.get(&n).and_then(|was| was.path.parent()).map(Path::to_path_buf)
            {
                self.0.retain(|_, f| f.path.parent() != Some(&at) || f.over.is_some());
                f.over = Some(at);
            }
            self.0.insert(n, f);
        }
    }
    pub fn layers(&self, n: &str) -> Vec<&String> {
        let mut all: Vec<_> = self.0.keys().filter(|k| k.rsplit(':').next() == Some(n)).collect();
        all.sort_by_key(|k| k.contains(':'));
        all
    }
    pub fn text(&self, n: &str) -> String {
        self.0.get(n).map(|f| String::from_utf8_lossy(&f.bytes).into_owned()).unwrap_or_default()
    }
    /// Faults carry a file's name. This gives each its path, so a terminal or an agent can open it.
    pub fn locate(&self, faults: Vec<Fault>) -> Vec<Fault> {
        faults.into_iter().map(|f| Fault { file: self.0.get(&f.file).map_or(f.file.clone(), |p| near_here(&p.path)), ..f }).collect()
    }
}
fn near_here(p: &std::path::Path) -> String {
    let whole = p.canonicalize().unwrap_or_else(|_| p.into());
    std::env::current_dir()
        .ok()
        .and_then(|d| Some(whole.strip_prefix(d.canonicalize().ok()?).ok()?.display().to_string()))
        .unwrap_or_else(|| p.display().to_string())
}

/// The sprite with only the symbols that `used` names.
pub fn trimmed(sprite: &str, used: &std::collections::BTreeSet<String>) -> String {
    let Some(start) = sprite.find("<symbol") else { return sprite.into() };
    let kept: Vec<&str> = sprite
        .split("<symbol id=\"")
        .skip(1)
        .filter_map(|s| s.split_once("</symbol>"))
        .map(|s| s.0)
        .filter(|s| s.split('"').next().is_some_and(|id| used.contains(id)))
        .collect();
    format!("{}{}</svg>", sprite[..start].trim_end(), kept.iter().map(|s| format!("<symbol id=\"{s}</symbol>")).collect::<String>())
}

/// One sprite from two. A symbol in `over` replaces the one with its id.
fn symbols(under: &str, over: &str) -> String {
    let id = |s: &str| s.split_once("id=\"").and_then(|x| x.1.split_once('"')).map(|x| x.0.to_string());
    let taken: Vec<_> = over.split("<symbol").skip(1).filter_map(id).collect();
    let kept: String = under
        .split("<symbol")
        .skip(1)
        .filter(|s| id(s).is_none_or(|i| !taken.contains(&i)))
        .filter_map(|s| s.split_once("</symbol>"))
        .map(|s| format!("<symbol{}</symbol>\n", s.0))
        .collect();
    match over.rfind("</svg>") {
        Some(end) => format!("{}{kept}{}", &over[..end], &over[end..]),
        None => over.into(),
    }
}

pub fn digest(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().take(6).map(|x| format!("{x:02x}")).collect()
}
/// `core.js` becomes `core.0a1b2c3d4e5f.js`, so a name never means two things.
pub fn hashed(name: &str, b: &[u8]) -> String {
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    format!("{stem}.{}.{end}", digest(b))
}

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
    fn blank(&self) -> Value {
        match self {
            Ty::Str | Ty::View => "".into(),
            Ty::Wrong => serde_json::json!({}),
            Ty::Int | Ty::Moment => 0.into(),
            Ty::Bool => false.into(),
            Ty::Money => serde_json::json!({"minor": 0, "currency": "AUD"}),
            Ty::Enum(_, v) => v[0].as_str().into(),
            Ty::List(_) => Value::Array(vec![]),
            Ty::Struct(s) => s.blank.clone(),
        }
    }
    /// Types written as data, for a theme that no Rust code knows about.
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
    /// The first field of a value read from outside that does not have its type, as a path.
    pub fn missing(&self, v: &Value) -> Option<String> {
        if self.holds(v) {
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
            (Ty::Struct(s), Value::Object(_)) => {
                s.fields.iter().find(|(n, t)| !t.holds(&v[n])).and_then(|(n, t)| inside(n.clone(), t.missing(&v[n])))
            }
            (Ty::List(t), Value::Array(l)) => {
                l.iter().enumerate().find(|x| !t.holds(x.1)).and_then(|(i, x)| inside(i.to_string(), t.missing(x)))
            }
            _ => Some(String::new()),
        }
    }
    /// Whether a value read from outside has this type.
    pub fn holds(&self, v: &Value) -> bool {
        kept::name(v).is_some()
            || match self {
                Ty::Str => v.is_string(),
                Ty::View | Ty::Wrong => false,
                Ty::Int | Ty::Moment => v.is_i64(),
                Ty::Bool => v.is_boolean(),
                Ty::Money => v["minor"].is_i64() && v["currency"].is_string(),
                Ty::Enum(_, vs) => v.as_str().is_some_and(|s| vs.iter().any(|x| x == s)),
                Ty::List(t) => v.as_array().is_some_and(|l| l.iter().all(|x| t.holds(x))),
                Ty::Struct(s) => s.fields.iter().all(|(n, t)| t.holds(&v[n])),
            }
    }
}

/// A choice whose names are not written as Rust would write them, such as the icons an app picks from: `names! { pub enum Icon { Box = "box", Building2 = "building-2" } }`. The first is the default.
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
impl Model for bool {
    fn ty() -> Ty {
        Ty::Bool
    }
}
impl Model for i32 {
    fn ty() -> Ty {
        Ty::Int
    }
}
impl Model for u32 {
    fn ty() -> Ty {
        Ty::Int
    }
}
impl<T: Model> Model for Vec<T> {
    fn ty() -> Ty {
        Ty::List(Box::new(T::ty()))
    }
}

/// Seconds since 1970 in UTC.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct Moment(pub i64);
impl Model for Moment {
    fn ty() -> Ty {
        Ty::Moment
    }
}

/// Reads and writes a `Moment` as APIs send it, such as `2026-01-31T09:30:00Z`: `#[serde(with = "view::iso")]`.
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

/// `minor` counts the currency's smallest unit, such as cents.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Money {
    pub minor: i64,
    pub currency: String,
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

/// What is wrong with a form, by the name of the field. A form cannot send one.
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

/// A value that is not known when a page is kept, and the name to ask for it by. A view prints it as it would print the value.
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
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Later::Now(v) => v.serialize(s),
            Later::Named(n) => std::collections::BTreeMap::from([(kept::LATER, n)]).serialize(s),
        }
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Later<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Later<T>, D::Error> {
        T::deserialize(d).map(Later::Now)
    }
}

/// A view that is already drawn, to put inside another. Only the renderer can make one, so it is printed as it is.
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
}
impl View {
    /// Takes back what a renderer drew, for a framework that kept it.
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
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<View, D::Error> {
        serde::de::IgnoredAny::deserialize(d).map(|_| View::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}
impl Pos {
    pub const START: Pos = Pos { line: 1, col: 1 };
}

#[derive(Debug, Clone)]
pub struct Fault {
    pub file: String,
    pub pos: Pos,
    pub text: String,
    pub help: Option<String>,
    pub code: &'static str,
}
impl Fault {
    pub fn new(file: &str, pos: Pos, code: &'static str, text: String, help: Option<String>) -> Fault {
        Fault { file: file.into(), pos, text, help, code }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}:{} {} {}", self.file, self.pos.line, self.pos.col, self.code, self.text)?;
        if let Some(h) = &self.help {
            write!(f, "\n  help: {h}")?;
        }
        Ok(())
    }
}

pub fn near<S: AsRef<str>>(want: &str, have: impl IntoIterator<Item = S>) -> Option<String> {
    have.into_iter()
        .map(|h| (dist(want, h.as_ref()), h.as_ref().to_string()))
        .filter(|(d, h)| *d <= 1 + h.len() / 3)
        .min_by_key(|(d, _)| *d)
        .map(|x| x.1)
}
pub fn hint(want: &str, have: impl IntoIterator<Item = impl AsRef<str>>) -> Option<String> {
    near(want, have).map(|h| format!("did you mean `{h}`?"))
}

fn dist(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = prev + (x != *y) as usize;
            prev = row[j + 1];
            row[j + 1] = cost.min(row[j] + 1).min(prev + 1);
        }
    }
    row[b.len()]
}
