use crate::{
    Pos,
    ir::VOID,
    plan::{Scope, close_brace},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub enum Node {
    Text(String, Pos, Vec<Pos>),
    El(El),
}
#[derive(Clone)]
pub struct El {
    pub tag: String,
    pub attrs: Vec<At>,
    pub kids: Rc<Vec<Node>>,
    pub pos: Pos,
}
#[derive(Clone)]
pub struct At {
    pub name: String,
    pub val: Option<String>,
    pub pos: Pos,
    pub from: Option<Rc<Scope>>,
    pub outside: bool,
}

impl El {
    pub fn get(&self, n: &str) -> Option<&At> {
        self.attrs.iter().find(|a| a.name == n)
    }
    pub fn text(&self, n: &str) -> Option<&str> {
        self.get(n).map(|a| a.val.as_deref().unwrap_or(""))
    }
}

const DECLARES: &[&str] = &["param", "let"];

const DEEP: usize = 60;

struct Src<'a> {
    last: Cell<(usize, Pos)>,
    s: &'a [u8],
    t: &'a str,
    i: usize,
    raw: bool,
    depth: usize,
    kept: usize,
}
type R<T> = Result<T, (Pos, String)>;

pub fn parse(t: &str, raw: bool) -> R<Vec<Node>> {
    let mut p = Src { last: Cell::new((0, Pos::START)), s: t.as_bytes(), t, i: 0, raw, depth: 0, kept: 0 };
    let n = p.nodes(None)?;
    if p.i < p.s.len() {
        return Err((p.at(p.i), "this closing tag opens nothing".into()));
    }
    Ok(n)
}

const ENTITIES: &[(&str, char)] = &[
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("shy", '\u{ad}'),
    ("hellip", '…'),
    ("ndash", '–'),
    ("mdash", '—'),
    ("middot", '·'),
    ("bull", '•'),
    ("times", '×'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
    ("larr", '←'),
    ("rarr", '→'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("ldquo", '“'),
    ("rdquo", '”'),
];

impl Src<'_> {
    fn at(&self, i: usize) -> Pos {
        let (from, before) = match self.last.get() {
            (n, p) if n <= i => (n, p),
            _ => (0, Pos::START),
        };
        let step = Pos::at(&self.t[from..], i - from);
        let col = if step.line == 1 { before.col + step.col - 1 } else { step.col };
        let pos = Pos { line: before.line + step.line - 1, col };
        self.last.set((i, pos));
        pos
    }
    fn opens(&self) -> bool {
        self.s[self.i] == b'<' && self.s.get(self.i + 1).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/' || *c == b'!')
    }
    fn nodes(&mut self, parent: Option<(&str, usize)>) -> R<Vec<Node>> {
        let mut out = vec![];
        loop {
            if self.i >= self.s.len() {
                return match parent {
                    Some((t, i)) => Err((self.at(i), format!("<{t}> is never closed"))),
                    None => Ok(out),
                };
            }
            if self.t[self.i..].starts_with("</") {
                return Ok(out);
            }
            if self.t[self.i..].starts_with("<!--") {
                let Some(n) = self.t[self.i..].find("-->") else {
                    return Err((self.at(self.i), "this comment is never closed".into()));
                };
                self.i += n + 3;
                continue;
            }
            if self.s[self.i] == b'<'
                && self.s.get(self.i + 1) == Some(&b'!')
                && self.t[self.i + 2..].get(..7).is_some_and(|d| d.eq_ignore_ascii_case("doctype"))
            {
                let Some(n) = self.t[self.i..].find('>') else {
                    return Err((self.at(self.i), "<!doctype> is never closed".into()));
                };
                self.i += n + 1;
                continue;
            }
            if self.opens() {
                out.push(Node::El(self.el()?));
                continue;
            }
            let a = self.i;
            self.i += 1;
            while self.i < self.s.len() && !self.opens() {
                self.i += 1
            }
            let raw = &self.t[a..self.i];
            let keep = self.raw || self.kept > 0;
            let lead = raw.len() - raw.trim_start().len();
            if keep {
                out.push(Node::Text(if self.raw { raw.into() } else { self.said(raw, a)? }, self.at(a), self.braces(a)))
            } else if !raw.trim().is_empty() {
                out.push(Node::Text(self.said(&squeeze(raw), a + lead)?, self.at(a + lead), self.braces(a)))
            } else if !raw.contains('\n') {
                out.push(Node::Text(" ".into(), self.at(a), vec![]))
            }
        }
    }
    fn braces(&self, from: usize) -> Vec<Pos> {
        let (mut at, mut out) = (from, vec![]);
        while let Some(i) = self.t[at..self.i].find('{') {
            out.push(self.at(at + i));
            at += i + close_brace(&self.t[at + i..self.i]).unwrap_or(1);
        }
        out
    }
    fn said(&self, text: &str, from: usize) -> R<String> {
        if self.raw || !text.contains('&') {
            return Ok(text.into());
        }
        let (mut out, mut rest) = (String::new(), text);
        while let Some(i) = rest.find('&') {
            out.push_str(&rest[..i]);
            rest = &rest[i..];
            let name = rest[1..]
                .find(';')
                .map(|n| &rest[1..n + 1])
                .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#'));
            let Some(name) = name else {
                out.push('&');
                rest = &rest[1..];
                continue;
            };
            let number = |n: &str| {
                n.strip_prefix(['x', 'X'])
                    .map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
                    .and_then(char::from_u32)
                    .filter(|c| !"{}\0".contains(*c))
            };
            let stands = match name.strip_prefix('#') {
                Some(n) => number(n),
                None => ENTITIES.iter().find(|e| e.0 == name).map(|e| e.1),
            };
            let Some(c) = stands else {
                return Err((self.at(from), format!("`&{name};` is not one this reads: write the character itself")));
            };
            out.push(c);
            rest = &rest[name.len() + 2..];
        }
        Ok(out + rest)
    }
    fn word(&mut self) -> String {
        let a = self.i;
        while self.i < self.s.len() && !b" \r\n\t/>=".contains(&self.s[self.i]) {
            self.i += 1
        }
        self.t[a..self.i].into()
    }
    fn space(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1
        }
    }
    fn line(&mut self, tag: usize) {
        if self.raw && self.t[..tag].rsplit('\n').next().unwrap_or("").trim().is_empty() {
            if self.t[self.i..].starts_with("\r\n") {
                self.i += 2
            } else if self.t[self.i..].starts_with('\n') {
                self.i += 1
            }
        }
    }
    fn el(&mut self) -> R<El> {
        let (start, pos) = (self.i, self.at(self.i));
        self.i += 1;
        let tag = self.word();
        let mut attrs = vec![];
        loop {
            self.space();
            if self.i >= self.s.len() {
                return Err((pos, format!("<{tag}> is never closed")));
            }
            if self.t[self.i..].starts_with("/>") {
                self.i += 2;
                self.line(start);
                return Ok(El { tag, attrs, kids: Rc::default(), pos });
            }
            if self.s[self.i] == b'>' {
                self.i += 1;
                break;
            }
            let a = self.i;
            let n = self.word();
            if n.is_empty() {
                return Err((self.at(a), "expected an attribute".into()));
            }
            let mut v = None;
            if self.i < self.s.len() && self.s[self.i] == b'=' {
                self.i += 1;
                if self.s.get(self.i) != Some(&b'"') {
                    return Err((self.at(self.i), format!("the value of `{n}` needs double quotes")));
                }
                self.i += 1;
                let b = self.i;
                while self.i < self.s.len() && self.s[self.i] != b'"' {
                    self.i += 1
                }
                if self.i >= self.s.len() {
                    return Err((self.at(b), format!("the value of `{n}` is never closed")));
                }
                v = Some(self.said(&self.t[b..self.i], b)?);
                self.i += 1;
            }
            attrs.push(At { name: n, val: v, pos: self.at(a), from: None, outside: false });
        }
        let kids = if VOID.contains(&tag.as_str()) || DECLARES.contains(&tag.as_str()) {
            vec![]
        } else {
            self.line(start);
            if self.depth == DEEP {
                return Err((pos, format!("<{tag}> is inside {DEEP} others, which is as deep as a view goes")));
            }
            self.depth += 1;
            let keeps = matches!(tag.as_str(), "pre" | "textarea") as usize;
            self.kept += keeps;
            let k = self.nodes(Some((&tag, start)))?;
            self.kept -= keeps;
            self.depth -= 1;
            let c = self.i;
            self.i += 2;
            let t = self.word();
            if t != tag {
                return Err((self.at(c), format!("</{t}> closes <{tag}>, opened at line {}", pos.line)));
            }
            self.space();
            if self.s.get(self.i) != Some(&b'>') {
                return Err((self.at(c), format!("</{t}> needs its `>`")));
            }
            self.i += 1;
            self.line(c);
            k
        };
        Ok(El { tag, attrs, kids: Rc::new(kids), pos })
    }
}

fn squeeze(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_whitespace() {
            if !o.ends_with(' ') {
                o.push(' ')
            }
        } else {
            o.push(c)
        }
    }
    if s.trim_start().len() < s.len() && s[..s.len() - s.trim_start().len()].contains('\n') {
        o = o.trim_start().into()
    }
    if s.trim_end().len() < s.len() && s[s.trim_end().len()..].contains('\n') {
        o = o.trim_end().into()
    }
    o
}
