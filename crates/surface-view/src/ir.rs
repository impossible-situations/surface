use crate::{
    Fault, Shape, Ty,
    expr::{Act, Expr},
};
use std::collections::{BTreeMap, BTreeSet};

pub const VOID: &[&str] = &["input", "br", "hr", "img", "link", "meta", "wbr", "source", "col"];

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub enum Ir {
    Raw(String),
    Attr(String, Expr),
    Text(String),
    Print(Expr),
    Drawn(Expr),
    El(Box<Tag>),
    Group(Option<Expr>, Option<(String, Expr)>, Vec<Ir>),
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Tag {
    pub tag: String,
    pub plain: Vec<(String, Option<String>)>,
    pub attrs: Vec<(String, Expr, bool)>,
    pub bind: Option<(Expr, Kind, bool)>,
    pub when: Option<(Expr, Option<usize>)>,
    pub each: Option<(String, Expr, Option<usize>)>,
    pub live_text: Option<Expr>,
    pub parts: Vec<usize>,
    pub kids: Vec<Ir>,
    pub root: Option<Vec<String>>,
    pub islands: Vec<String>,
    pub idle: bool,
}
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Text,
    Int,
    Check,
    Member,
    Pick,
    Choice,
}

pub enum Part {
    Text(Expr),
    Attr(String, Expr),
    Bind(Expr, Kind),
    On(String, Box<Act>, Option<Shape>),
    When(Expr),
    Each(Expr),
}

/// What a form sends, so a release can tell whether it still accepts a page from the last one.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sends {
    pub action: String,
    pub fields: BTreeMap<String, bool>,
}

/// A view ready to draw. What is skipped is only wanted while an app is built.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub name: String,
    pub ir: Vec<Ir>,
    pub markdown: bool,
    #[serde(skip)]
    pub file: String,
    #[serde(skip)]
    pub parts: Vec<(Part, Vec<String>)>,
    #[serde(skip)]
    pub live: Vec<(String, Ty)>,
    #[serde(skip)]
    pub own: Vec<String>,
    #[serde(skip)]
    pub classes: Vec<(String, String)>,
    #[serde(skip)]
    pub utils: Vec<String>,
    #[serde(skip)]
    pub states: Vec<(String, String, Vec<String>)>,
    #[serde(skip)]
    pub comps: Vec<String>,
    #[serde(skip)]
    pub sends: Vec<Sends>,
    #[serde(skip)]
    pub reads: BTreeSet<&'static str>,
    #[serde(skip)]
    pub asks: BTreeSet<(String, String)>,
    #[serde(skip)]
    pub notes: Vec<Fault>,
    #[serde(skip)]
    pub islands: BTreeSet<String>,
    #[serde(skip)]
    pub symbols: BTreeSet<(String, String)>,
}
const ISLAND: &str = "data-island=\"";
impl Plan {
    /// Swaps the name of each script for its address, so a page names only the scripts that are on it.
    pub fn placed(mut self, at: &dyn Fn(&str) -> Option<String>) -> Plan {
        fn each(names: &str, at: &dyn Fn(&str) -> Option<String>) -> String {
            names.split(' ').map(|n| at(n).unwrap_or_else(|| n.into())).collect::<Vec<_>>().join(" ")
        }
        fn walk(all: &mut [Ir], at: &dyn Fn(&str) -> Option<String>) {
            for n in all {
                match n {
                    Ir::Raw(s) if s.contains(ISLAND) => {
                        let mut parts = s.split(ISLAND);
                        let mut out = parts.next().unwrap_or("").to_string();
                        for p in parts {
                            let (names, rest) = p.split_once('"').unwrap_or((p, ""));
                            out += &format!("{ISLAND}{}\"{rest}", each(names, at));
                        }
                        *s = out;
                    }
                    Ir::El(t) => {
                        for i in &mut t.islands {
                            *i = each(i, at)
                        }
                        walk(&mut t.kids, at)
                    }
                    Ir::Group(_, _, kids) => walk(kids, at),
                    _ => {}
                }
            }
        }
        walk(&mut self.ir, at);
        self
    }
}
