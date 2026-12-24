use crate::{Fault, Files, Pos, near};
use lightningcss::{
    css_modules::{Config, Pattern},
    properties::custom::Variable,
    properties::{Property, PropertyId},
    stylesheet::{MinifyOptions, ParserOptions, PrinterOptions, StyleSheet},
    targets::{Browsers, Targets},
    values::{color::CssColor, length::LengthValue, time::Time},
    visit_types,
    visitor::{Visit, VisitTypes, Visitor},
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The oldest browsers the output has to work in. Prefixes and fallbacks follow from this line alone.
fn targets() -> Targets {
    let v = |major: u32, minor: u32| Some(major << 16 | minor << 8);
    Targets::from(Browsers {
        chrome: v(123, 0),
        edge: v(123, 0),
        firefox: v(128, 0),
        safari: v(17, 5),
        ios_saf: v(17, 5),
        ..Browsers::default()
    })
}

pub struct Decl {
    pub name: String,
    pub css: String,
    pub sets: Vec<String>,
}
type Set = (Vec<String>, String);
/// The class list to print, then which of its names are the component's own and which are utilities.
type Resolved = (String, Vec<String>, Vec<String>);
pub struct Class {
    pub pos: Pos,
    pub base: Vec<Decl>,
}
pub struct Sheet {
    pub file: String,
    pub src: String,
    pub classes: BTreeMap<String, Class>,
    pub states: Vec<(String, String, Pos)>,
}
pub struct Styles {
    pub sheets: BTreeMap<String, Sheet>,
    pub tokens: BTreeSet<String>,
    reset: String,
    token_src: String,
    base_src: String,
}

const FIXED: &[(&str, &str, &str)] = &[
    ("flex", "display", "flex"),
    ("grid", "display", "grid"),
    ("flex-wrap", "flex-wrap", "wrap"),
    ("flex-col", "flex-direction", "column"),
    ("grow", "flex-grow", "1"),
    ("items-center", "align-items", "center"),
    ("items-end", "align-items", "flex-end"),
    ("justify-between", "justify-content", "space-between"),
];
const SCALED: &[(&str, &str)] = &[("gap", "gap"), ("p", "padding"), ("mt", "margin-block-start"), ("mb", "margin-block-end")];

fn at(s: &str, i: usize) -> Pos {
    let b = &s[..i];
    Pos { line: b.matches('\n').count() + 1, col: b.chars().rev().take_while(|c| *c != '\n').count() + 1 }
}
fn word(s: &str) -> &str {
    &s[..s.find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')).unwrap_or(s.len())]
}

enum Bit<'a> {
    Open(usize, &'a str),
    Decl(usize, &'a str),
    Close,
}

/// Finds where each rule and declaration starts, so a fault can name its line. Lightning CSS decides what they mean.
fn scan<'a>(src: &'a str, f: &mut dyn FnMut(Bit<'a>)) {
    let b = src.as_bytes();
    let (mut a, mut i, mut round) = (0, 0, 0);
    let trim = |a: usize, i: usize| {
        let t = &src[a..i];
        (a + t.len() - t.trim_start().len(), t.trim())
    };
    while i < b.len() {
        if src.is_char_boundary(i) && src[i..].starts_with("/*") {
            i += src[i..].find("*/").map_or(src.len() - i, |n| n + 2);
            if src[a..i].trim_start().starts_with("/*") {
                a = i
            }
            continue;
        }
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += 1 + (b[i] == b'\\') as usize
                }
            }
            b'(' => round += 1,
            b')' => round -= 1,
            b'{' => {
                let (p, t) = trim(a, i);
                f(Bit::Open(p, t));
                a = i + 1
            }
            c @ (b';' | b'}') if round == 0 => {
                let (p, t) = trim(a, i);
                if !t.is_empty() {
                    f(Bit::Decl(p, t))
                }
                if c == b'}' {
                    f(Bit::Close)
                }
                a = i + 1
            }
            _ => {}
        }
        i += 1;
    }
}

#[derive(Default)]
struct Look {
    vars: Vec<String>,
    colour: bool,
    long: Option<String>,
    time: bool,
}
impl<'i> Visitor<'i> for Look {
    type Error = std::convert::Infallible;
    fn visit_types(&self) -> VisitTypes {
        visit_types!(COLORS | LENGTHS | TIMES | VARIABLES)
    }
    fn visit_color(&mut self, c: &mut CssColor) -> Result<(), Self::Error> {
        let clear = matches!(c, CssColor::RGBA(c) if c.alpha == 0);
        self.colour |= !clear && !matches!(c, CssColor::CurrentColor | CssColor::System(_));
        Ok(())
    }
    fn visit_length(&mut self, l: &mut LengthValue) -> Result<(), Self::Error> {
        match l {
            LengthValue::Px(n) if n.abs() > 2.0 => self.long = Some(format!("{n}px")),
            LengthValue::Rem(n) if *n != 0.0 => self.long = Some(format!("{n}rem")),
            _ => {}
        }
        Ok(())
    }
    fn visit_time(&mut self, t: &mut Time) -> Result<(), Self::Error> {
        self.time |= t.to_ms() != 0.0;
        Ok(())
    }
    fn visit_variable(&mut self, v: &mut Variable<'i>) -> Result<(), Self::Error> {
        self.vars.push(v.name.ident.0.to_string());
        v.visit_children(self)
    }
}

/// Every longhand a property sets, with logical sides folded onto physical ones so `margin-top` meets `margin-block-start`.
fn sets(id: &PropertyId<'_>) -> Vec<String> {
    match id.longhands() {
        Some(l) => l.iter().flat_map(sets).collect(),
        None => {
            let mut n = id.name().to_string();
            for (l, p) in [("block-start", "top"), ("block-end", "bottom"), ("inline-start", "left"), ("inline-end", "right")] {
                n = n.replace(l, p)
            }
            vec![match n.strip_prefix("inset-") {
                Some(s) => s.into(),
                None => match n.as_str() {
                    "inline-size" => "width".into(),
                    "block-size" => "height".into(),
                    _ => n,
                },
            }]
        }
    }
}

fn reaches(src: &str, tags: &[&str]) -> Vec<(String, Pos)> {
    let mut out = vec![];
    scan(src, &mut |b| {
        if let Bit::Open(a, t) = b
            && !t.starts_with('@')
        {
            for (i, _) in t
                .char_indices()
                .filter(|(i, c)| c.is_ascii_lowercase() && !t[..*i].ends_with(|p: char| p.is_alphanumeric() || "-_.:#[\"=".contains(p)))
            {
                let w = word(&t[i..]);
                if tags.contains(&w) {
                    out.push((w.into(), at(src, a + i)))
                }
            }
        }
    });
    out
}

impl Styles {
    pub fn read(files: &Files, tags: &[(&str, &str)]) -> Result<Styles, Vec<Fault>> {
        let read = |n: &str| files.text(n);
        let all = |n: &str| files.layers(n).iter().map(|n| read(n)).collect::<Vec<_>>().join("\n");
        let (reset, token_src, base_src) = (all("reset.css"), all(crate::FACES) + &all("tokens.css"), all("base.css"));
        let mut tokens = BTreeSet::new();
        scan(&token_src, &mut |b| {
            if let Bit::Decl(_, t) = b
                && let Some((n, _)) = t.split_once(':')
                && n.starts_with("--")
            {
                tokens.insert(n.trim().to_string());
            }
        });
        let mut bad = vec![];
        for n in ["reset.css", crate::FACES, "tokens.css"].iter().flat_map(|n| files.layers(n)) {
            Self::parses(n, &read(n), &mut bad)
        }
        for n in files.layers("base.css") {
            for (c, x) in &Self::sheet(n, &read(n), &tokens, &mut bad).classes {
                bad.push(Fault {
                    file: n.clone(),
                    pos: x.pos,
                    text: format!("`.{c}` is a class, and base.css styles bare elements"),
                    help: Some("move it to a component's stylesheet".into()),
                    code: "style",
                })
            }
        }
        let mut sheets = BTreeMap::new();
        for file in files.0.keys() {
            let Some(n) = file
                .strip_suffix(".css")
                .filter(|_| file != crate::FACES && !crate::LAYERED.iter().any(|l| file.rsplit(':').next() == Some(l)))
            else {
                continue;
            };
            let src = read(file);
            let others: Vec<&str> = tags.iter().filter(|t| t.1 != n).map(|t| t.0).collect();
            for (tag, pos) in reaches(&src, &others) {
                bad.push(Fault {
                    file: file.clone(),
                    pos,
                    text: format!("this reaches into <{tag}>, which has its own stylesheet"),
                    help: Some("pass it a parameter, or arrange it with a utility class".into()),
                    code: "style",
                })
            }
            sheets.insert(n.to_string(), Self::sheet(file, &src, &tokens, &mut bad));
        }
        if bad.is_empty() { Ok(Styles { sheets, tokens, reset, token_src, base_src }) } else { Err(bad) }
    }

    fn parses(file: &str, src: &str, bad: &mut Vec<Fault>) {
        if let Err(e) = StyleSheet::parse(src, ParserOptions::default()) {
            let pos = e.loc.as_ref().map_or(Pos { line: 1, col: 1 }, |l| Pos { line: l.line as usize + 1, col: l.column as usize });
            bad.push(Fault { file: file.into(), pos, text: e.kind.to_string(), help: None, code: "style" });
        }
    }

    fn sheet(file: &str, src: &str, tokens: &BTreeSet<String>, bad: &mut Vec<Fault>) -> Sheet {
        Self::parses(file, src, bad);
        let mut own = tokens.clone();
        scan(src, &mut |b| {
            if let Bit::Decl(_, t) = b
                && let Some((n, _)) = t.split_once(':')
                && n.starts_with("--")
            {
                own.insert(n.trim().to_string());
            }
        });
        let tokens = &own;
        let mut classes: BTreeMap<String, Class> = BTreeMap::new();
        let (mut states, mut open): (Vec<_>, Vec<(String, Vec<Set>)>) = (vec![], vec![]);
        scan(src, &mut |bit| {
            let mut fault = |i: usize, text: String, help: Option<String>| {
                bad.push(Fault { file: file.into(), pos: at(src, i), text, help, code: "style" })
            };
            match bit {
                Bit::Close => {
                    open.pop();
                }
                Bit::Open(a, t) => {
                    if !t.starts_with('@') {
                        for (i, _) in t.match_indices('.').filter(|x| !(t.contains("::view-transition") && t[..x.0].ends_with('*'))) {
                            let w = word(&t[i + 1..]);
                            if !w.is_empty() && !w.as_bytes()[0].is_ascii_digit() {
                                classes.entry(w.into()).or_insert(Class { pos: at(src, a + i), base: vec![] });
                            }
                        }
                        for (i, _) in t.match_indices('#') {
                            fault(a + i, "an id selector outranks every class".into(), Some("give the element a class".into()))
                        }
                        for (i, _) in t.match_indices("[data-") {
                            let n = word(&t[i + 1..]);
                            if let Some(v) = t[i + 1 + n.len()..].strip_prefix('=') {
                                states.push((n.into(), word(v.trim_start_matches('"')).into(), at(src, a + i)))
                            }
                        }
                        if open.is_empty()
                            && let Some(c) = t.strip_prefix('.').filter(|c| word(c) == *c)
                            && !classes[c].base.is_empty()
                        {
                            fault(a, format!("`.{c}` is written twice"), Some("put both rules in one".into()))
                        }
                    }
                    open.push((t.into(), vec![]));
                }
                Bit::Decl(a, t) => {
                    let Some((prop, v)) = t.split_once(':') else { return };
                    let (prop, start) = (prop.trim(), a + prop.len() + 1 + v.len() - v.trim_start().len());
                    let v = v.trim();
                    let find = |s: &str| start + v.find(s).unwrap_or(0);
                    if v.contains("!important") {
                        fault(
                            find("!important"),
                            "`!important` is refused".into(),
                            Some("layers already put a component above the base and a utility above a component".into()),
                        )
                    }
                    let id = PropertyId::from(prop);
                    let Ok(mut p) = Property::parse_string(id.clone(), v, ParserOptions::default()) else { return };
                    let mut look = Look::default();
                    let _ = p.visit(&mut look);
                    for n in look.vars.iter().filter(|n| !tokens.contains(*n)) {
                        fault(find(n), format!("there is no token `{n}`"), near(n, tokens.iter()).map(|h| format!("did you mean `{h}`?")))
                    }
                    if look.colour {
                        fault(start, "a colour is written here".into(), Some("name a token from tokens.css".into()))
                    }
                    if let Some(l) = look.long {
                        fault(start, format!("the length `{l}` is off the scale"), Some("name a space, size or radius token".into()))
                    }
                    if look.time {
                        fault(
                            start,
                            "a duration is written here".into(),
                            Some("name a motion token, which is zero for people who ask for less motion".into()),
                        )
                    }
                    let sets = sets(&id);
                    if let Some((_, before)) = open.last_mut() {
                        if let Some((_, was)) = before.iter().find(|(s, _)| s.iter().all(|x| sets.contains(x))) {
                            fault(
                                a,
                                format!("`{prop}` undoes the `{was}` above it"),
                                Some(format!("delete `{was}`, or write it after `{prop}`")),
                            )
                        }
                        before.push((sets.clone(), prop.into()));
                    }
                    if let [(sel, _)] = open.as_slice()
                        && let Some(c) = sel.strip_prefix('.').and_then(|c| classes.get_mut(c))
                    {
                        c.base.push(Decl {
                            name: prop.into(),
                            css: p.to_css_string(false, PrinterOptions::default()).unwrap_or_else(|_| t.into()),
                            sets,
                        });
                    }
                }
            }
        });
        Sheet { file: file.into(), src: src.into(), classes, states }
    }

    pub fn utility(&self, n: &str) -> Option<(&'static str, String)> {
        if let Some(f) = FIXED.iter().find(|f| f.0 == n) {
            return Some((f.1, f.2.into()));
        }
        let (p, s) = n.split_once('-')?;
        let (_, prop) = SCALED.iter().find(|x| x.0 == p)?;
        self.tokens.contains(&format!("--space-{s}")).then(|| (*prop, format!("var(--space-{s})")))
    }
    fn steps(&self) -> Vec<&str> {
        self.tokens.iter().filter_map(|t| t.strip_prefix("--space-")).collect()
    }
    fn names(&self) -> Vec<String> {
        FIXED
            .iter()
            .map(|f| f.0.to_string())
            .chain(SCALED.iter().flat_map(|p| self.steps().into_iter().map(move |s| format!("{}-{s}", p.0))))
            .collect()
    }

    pub fn resolve(&self, comp: &str, list: &str, own: bool) -> Result<Resolved, (String, Option<String>)> {
        let sheet = self.sheets.get(comp).filter(|_| own);
        let (mut out, mut used, mut utils) = (vec![], vec![], vec![]);
        let mut held: HashMap<String, &str> = HashMap::new();
        for c in list.split_whitespace() {
            let sets: Vec<String> = if let Some(k) = sheet.and_then(|s| s.classes.get(c)) {
                out.push(format!("{comp}_{c}"));
                used.push(c.to_string());
                k.base.iter().flat_map(|d| d.sets.clone()).collect()
            } else if let Some((p, _)) = self.utility(c) {
                out.push(c.into());
                utils.push(c.to_string());
                sets(&PropertyId::from(p))
            } else {
                let have: Vec<String> = sheet.iter().flat_map(|s| s.classes.keys().cloned()).chain(self.names()).collect();
                let h = near(c, have.iter()).map(|h| format!("did you mean `{h}`?")).or(Some(if own {
                    format!("add it to {comp}.css, or use a layout utility")
                } else {
                    "a component takes layout utilities only; change its look in its own stylesheet".into()
                }));
                return Err((format!("`{c}` is not a class of {comp} or a layout utility"), h));
            };
            for s in sets {
                if let Some(o) = held.insert(s.clone(), c).filter(|o| *o != c) {
                    return Err((
                        format!("`{o}` and `{c}` both set {s}"),
                        Some("the order of names here decides nothing, so set it in one of them".into()),
                    ));
                }
            }
        }
        Ok((out.join(" "), used, utils))
    }

    /// Classes of the same name that say the same things in two components.
    pub fn notes(&self) -> Vec<Fault> {
        let all: Vec<_> = self
            .sheets
            .values()
            .flat_map(|s| s.classes.iter().filter(|(n, k)| *n != "root" && !k.base.is_empty()).map(move |(n, k)| (s, n, k)))
            .collect();
        let mut out = vec![];
        for (i, (s, n, k)) in all.iter().enumerate() {
            for (s2, n2, k2) in &all[i + 1..] {
                if s.file == s2.file {
                    continue;
                }
                let both: Vec<_> = k.base.iter().filter(|d| k2.base.iter().any(|e| e.css == d.css)).map(|d| d.name.as_str()).collect();
                if both.iter().all(|p| {
                    ["display", "gap", "padding", "margin", "align", "justify", "grid", "flex", "inline-size", "font-size"]
                        .iter()
                        .any(|l| p.starts_with(l))
                }) {
                    continue;
                }
                let most = k.base.len().max(k2.base.len());
                if (n == n2 && both.len() == most) || (both.len() >= 3 && both.len() * 3 >= most * 2) {
                    let (l, whole) = (&s2.classes[*n2].pos.line, both.len() == most);
                    out.push(Fault {
                        file: s.file.clone(),
                        pos: k.pos,
                        text: format!(
                            "`.{n}` {} `.{n2}` at {}:{l} ({})",
                            if whole { "is the same as" } else { "nearly matches" },
                            s2.file,
                            both.join(", ")
                        ),
                        help: Some("one shared component would hold it once".into()),
                        code: "note",
                    });
                }
            }
        }
        out
    }

    /// What there is to reuse: read this before writing a class.
    pub fn list(&self) -> String {
        let mut o = String::from("tokens\n");
        let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for t in &self.tokens {
            let t = &t[2..];
            groups.entry(t.split_once('-').map_or("other", |x| x.0)).or_default().push(t);
        }
        for v in groups.values() {
            o += &format!("  {}\n", v.iter().map(|t| format!("--{t}")).collect::<Vec<_>>().join("  "))
        }
        o += "utilities\n";
        for f in FIXED {
            o += &format!("  {:<16} {}: {}\n", f.0, f.1, f.2)
        }
        for s in SCALED {
            o += &format!("  {:<16} {}: var(--space-…)\n", format!("{}-{{{}}}", s.0, self.steps().join(",")), s.1)
        }
        o += "stylesheets\n";
        for s in self.sheets.values() {
            o += &format!(
                "  {:<16} {}\n",
                s.file,
                s.classes
                    .iter()
                    .map(|(n, k)| format!(
                        ".{n}{}",
                        if k.base.is_empty() {
                            String::new()
                        } else {
                            format!(" ({})", k.base.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", "))
                        }
                    ))
                    .collect::<Vec<_>>()
                    .join("  ")
            )
        }
        o
    }

    /// Styles for a message, where nothing can be looked up: every token is replaced by its light value, and every colour is one that an old mail program reads.
    pub fn letter(&self, comps: &BTreeSet<String>, utils: &BTreeSet<String>) -> Result<String, String> {
        let known = roots(&self.token_src);
        let own: String = self
            .base_src
            .split_inclusive('}')
            .filter(|r| r.split('{').next().is_some_and(|s| !s.contains('@') && s.split(',').all(|s| LETTER.contains(&s.trim()))))
            .collect();
        let mut o = format!("body{{margin:0}}{own}");
        for c in comps {
            if let Some(s) = self.sheets.get(c) {
                let modules =
                    Config { pattern: Pattern::parse("[name]_[local]").unwrap(), custom_idents: false, grid: false, ..Config::default() };
                o += &StyleSheet::parse(
                    &s.src,
                    ParserOptions { filename: s.file.clone(), css_modules: Some(modules), ..ParserOptions::default() },
                )
                .unwrap()
                .to_css(PrinterOptions::default())
                .unwrap()
                .code;
            }
        }
        for u in utils {
            let (p, v) = self.utility(u).unwrap();
            o += &format!(".{u}{{{p}:{v}}}");
        }
        let o = light(&settled(&o, &known, 0)?);
        let old = Targets::from(Browsers { chrome: Some(49 << 16), safari: Some(9 << 16), ..Browsers::default() });
        let mut all = StyleSheet::parse(&o, ParserOptions::default()).map_err(|e| e.to_string())?;
        all.minify(MinifyOptions { targets: old, ..MinifyOptions::default() }).map_err(|e| e.to_string())?;
        Ok(in_pixels(
            &all.to_css(PrinterOptions { minify: true, targets: old, ..PrinterOptions::default() }).map_err(|e| e.to_string())?.code,
        ))
    }

    pub fn bundle(&self, comps: &BTreeSet<String>, utils: &BTreeSet<String>, assets: &BTreeMap<String, String>) -> String {
        let mut o = format!(
            "@layer reset,tokens,base,brand,component,utility;\n@layer reset{{{}[hidden]:not([hidden=until-found]){{display:none!important}}}}\n",
            self.reset
        );
        o += &format!("@layer tokens{{{}}}\n@layer base{{{}}}\n@layer component{{\n", self.token_src, self.base_src);
        for c in comps {
            if let Some(s) = self.sheets.get(c) {
                let modules =
                    Config { pattern: Pattern::parse("[name]_[local]").unwrap(), custom_idents: false, grid: false, ..Config::default() };
                let sheet = StyleSheet::parse(
                    &s.src,
                    ParserOptions { filename: s.file.clone(), css_modules: Some(modules), ..ParserOptions::default() },
                )
                .unwrap();
                o += &sheet.to_css(PrinterOptions::default()).unwrap().code;
            }
        }
        o += "}\n@layer utility{";
        for u in utils {
            let (p, v) = self.utility(u).unwrap();
            o += &format!(".{u}{{{p}:{v}}}");
        }
        o += "}\n";
        for (n, real) in assets {
            o = o.replace(&format!("/assets/{n}"), &format!("/assets/{real}"))
        }
        let mut all = StyleSheet::parse(&o, ParserOptions::default()).unwrap();
        all.minify(MinifyOptions { targets: targets(), ..MinifyOptions::default() }).unwrap();
        all.to_css(PrinterOptions { minify: true, targets: targets(), ..PrinterOptions::default() }).unwrap().code
    }
}

/// What a message has of the page's own elements.
const LETTER: &[&str] = &["body", "h1", "h2", "h3", "strong", "th", "a", "small", "p", "table", "td", "ul", "ol", "li"];

/// The tokens every page has, where a later one replaces the one before.
fn roots(src: &str) -> BTreeMap<String, String> {
    let mut plain = String::new();
    let mut rest = src;
    while let Some((before, after)) = rest.split_once("/*") {
        plain += before;
        rest = after.split_once("*/").map_or("", |x| x.1)
    }
    plain += rest;
    let (mut out, mut depth, mut head, mut from) = (BTreeMap::new(), 0, String::new(), 0);
    for (i, c) in plain.char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    head = plain[from..i].trim().into();
                    from = i + 1
                }
                depth += 1
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if head == ":root" {
                        for d in plain[from..i].split(';') {
                            if let Some((n, v)) = d.split_once(':') {
                                out.insert(n.trim().into(), v.trim().into());
                            }
                        }
                    }
                    from = i + 1
                }
            }
            _ => {}
        }
    }
    out
}
/// What is between the bracket that opens at `from` and the one that closes it, and where that ends.
fn within(s: &str, from: usize) -> Option<(&str, usize)> {
    let mut depth = 0;
    for (i, c) in s[from..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[from + 1..from + i], from + i + 1));
                }
            }
            _ => {}
        }
    }
    None
}
fn halves(s: &str) -> (&str, Option<&str>) {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return (s[..i].trim(), Some(s[i + 1..].trim())),
            _ => {}
        }
    }
    (s.trim(), None)
}
fn settled(s: &str, known: &BTreeMap<String, String>, deep: u8) -> Result<String, String> {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("var(") {
        let Some((inside, end)) = within(rest, i + 3) else { break };
        let (name, other) = halves(inside);
        let value = known
            .get(name)
            .map(String::as_str)
            .or(other)
            .filter(|_| deep < 16)
            .ok_or_else(|| format!("`{name}` is not known before the page is open, so a letter cannot use it"))?;
        out += &rest[..i];
        out += &settled(value, known, deep + 1)?;
        rest = &rest[end..];
    }
    Ok(out + rest)
}
fn light(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("light-dark(") {
        let Some((inside, end)) = within(rest, i + 10) else { break };
        out += &rest[..i];
        out += &light(halves(inside).0);
        rest = &rest[end..];
    }
    out + rest
}
fn in_pixels(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("rem") {
        let from = rest[..i].rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |x| x + 1);
        match rest[from..i].parse::<f64>() {
            Ok(n) => {
                out += &rest[..from];
                out += &format!("{}px", (n * 1600.0).round() / 100.0)
            }
            Err(_) => out += &rest[..i + 3],
        }
        rest = &rest[i + 3..];
    }
    out + rest
}
