use crate::expr::{self, Act, Env, Expr, Form, R, fold};
use crate::html::{self, At, El, Node};
use crate::parts::{self, Def, Param, Takes};
use crate::reader::Look;
use crate::render::{attr, esc};
use crate::{Fault, Files, Pos, Ty, hint};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    rc::Rc,
};

pub use crate::ir::*;

pub struct Set {
    pub css: crate::css::Styles,
    views: HashMap<String, (String, Rc<Vec<Node>>)>,
    texts: HashMap<String, (String, Rc<Vec<Node>>)>,
    pub defs: BTreeMap<String, Rc<Def>>,
    own: HashMap<String, Vec<String>>,
    islands: HashMap<String, (Option<Vec<String>>, Vec<String>)>,
    sprites: BTreeMap<String, Vec<String>>,
    pub assets: BTreeMap<String, String>,
    modules: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Args {
    map: Option<Rc<HashMap<String, Expr>>>,
    given: Rc<Vec<String>>,
    parts: Rc<Vec<String>>,
    outer: Rc<HashMap<String, Option<Rc<Shared>>>>,
    kids: Rc<Vec<Node>>,
    up: Option<Rc<Scope>>,
}
pub struct Scope {
    args: Args,
    file: String,
}
struct Shared {
    map: HashMap<String, Expr>,
    parts: Vec<String>,
}
struct Around {
    name: String,
    shared: Rc<Shared>,
    seen: Vec<(String, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Reader,
    Machine,
    Keep,
}

struct Island {
    name: String,
    have: Vec<String>,
}

struct Comp<'a> {
    set: &'a Set,
    p: Plan,
    file: String,
    faults: Vec<Fault>,
    scope: Vec<String>,
    rows: Vec<(String, Expr, Ty)>,
    islands: Vec<Island>,
    around: Vec<Around>,
    alone: Vec<String>,
    moved: Vec<(Expr, String, Pos)>,
    posts: Vec<(Expr, String)>,
    named: Vec<(String, bool, String, Pos)>,
    own: Vec<String>,
    labels: usize,
    paragraph: bool,
    ids: usize,
    fresh: usize,
    depth: usize,
    used: Vec<(String, Pos)>,
}

const TOLD: &[&str] = &["aria-label", "aria-description", "aria-valuetext", "title", "placeholder", "alt", "label"];
/// From "optional tags" in the HTML standard.
const ENDS_A_PARAGRAPH: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "details",
    "dialog",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "search",
    "section",
    "table",
    "ul",
];
const LINKS: &[&str] = &["href", "src", "action", "formaction", "from", "draft", "stream"];

impl Set {
    pub fn read(files: &Files, modules: &[String]) -> Result<Set, Vec<Fault>> {
        let (mut views, mut texts, mut defs, mut own, mut islands, mut bad) =
            (HashMap::new(), HashMap::new(), BTreeMap::new(), HashMap::new(), HashMap::new(), vec![]);
        for n in files.0.keys() {
            for (end, raw) in [(".view.html", false), (".view.md", true)] {
                let Some(k) = n.strip_suffix(end) else { continue };
                match html::parse(&files.text(n), raw) {
                    Ok(x) if raw => {
                        texts.insert(k.to_string(), (n.clone(), Rc::new(x)));
                    }
                    Ok(x) => {
                        if !parts::read(n, k, &x, &mut defs, &mut bad) {
                            views.insert(k.to_string(), (n.clone(), Rc::new(x)));
                        }
                    }
                    Err((pos, text)) => bad.push(Fault::new(n, pos, "markup", text, None)),
                }
            }
            let Some(k) = n.strip_suffix(".ts") else { continue };
            let t = files.text(n);
            let id = |s: &str| s.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap().to_string();
            if t.contains("island(\"") {
                islands.insert(k.to_string(), (crate::acts::of(&t), t.split("parts.").skip(1).map(id).collect::<Vec<_>>()));
            } else {
                own.insert(k.to_string(), t.split("export const ").skip(1).map(id).collect());
            }
        }
        let tags: Vec<(&str, &str)> = defs.values().filter(|d: &&Rc<Def>| d.is_tag()).map(|d| (d.name.as_str(), d.stem.as_str())).collect();
        let css = match crate::css::Styles::read(files, &tags) {
            Ok(c) => Some(c),
            Err(e) => {
                bad.extend(e);
                None
            }
        };
        let sprites = files
            .0
            .keys()
            .filter(|n| n.ends_with(".svg"))
            .map(|n| (n.clone(), files.text(n).split("<symbol id=\"").skip(1).map(|s| s[..s.find('"').unwrap()].to_string()).collect()))
            .collect();
        let faces = files.text(crate::FACES);
        let assets = files
            .0
            .iter()
            .filter(|(n, _)| n.ends_with(".svg") || n.ends_with(".woff2") && faces.contains(&format!("/assets/{n}")))
            .map(|(n, f)| (n.clone(), crate::hashed(n, &f.bytes)))
            .collect();
        match css {
            Some(css) if bad.is_empty() => Ok(Set { css, views, texts, defs, own, islands, sprites, assets, modules: modules.to_vec() }),
            _ => Err(bad),
        }
    }

    pub fn plan(&self, name: &str, ty: &Ty) -> Result<Plan, Vec<Fault>> {
        self.make(name, ty, &self.views, "view.html")
    }
    pub fn has_text(&self, name: &str) -> bool {
        self.texts.contains_key(name)
    }
    pub fn text(&self, name: &str, ty: &Ty) -> Result<Plan, Vec<Fault>> {
        self.make(name, ty, &self.texts, "view.md")
    }

    fn make(&self, name: &str, ty: &Ty, from: &HashMap<String, (String, Rc<Vec<Node>>)>, end: &str) -> Result<Plan, Vec<Fault>> {
        let Ty::Struct(shape) = ty else {
            return Err(vec![Fault::new(name, Pos::START, "model", "a page's data is a record".into(), None)]);
        };
        let Some((file, nodes)) = from.get(name) else {
            return Err(vec![Fault::new(name, Pos::START, "model", format!("there is no {name}.{end}"), hint(name, from.keys()))]);
        };
        let p = Plan { name: name.into(), file: file.clone(), comps: vec![name.into()], markdown: end == "view.md", ..Default::default() };
        let own = self.own.get(name).cloned().unwrap_or_default();
        let mut c = Comp {
            set: self,
            p,
            file: file.clone(),
            own,
            faults: vec![],
            scope: vec![],
            rows: vec![],
            islands: vec![],
            around: vec![],
            alone: vec![],
            moved: vec![],
            posts: vec![],
            named: vec![],
            labels: 0,
            paragraph: false,
            ids: 0,
            fresh: 0,
            depth: 0,
            used: vec![],
        };
        let mut env = Env { names: shape.fields.iter().map(|(n, t)| (n.clone(), t.clone(), false)).collect() };
        c.p.ir = c.nodes(nodes, &mut env, &Args::default(), None);
        c.finish(file)
    }
}

impl<'a> Comp<'a> {
    fn finish(mut self, file: &str) -> Result<Plan, Vec<Fault>> {
        let mut told: Vec<Expr> = vec![];
        for (l, file, pos) in std::mem::take(&mut self.moved) {
            if told.contains(&l) || !self.posts.iter().any(|p| p.0 == l) || self.posts.iter().any(|p| p.0 == l && p.1.is_empty()) {
                continue;
            }
            let row = &self.posts.iter().find(|p| p.0 == l).unwrap().1;
            self.faults.push(Fault::new(
                &file,
                pos,
                "form",
                "this list changes here, but no row of it always posts a field, so the server cannot see the change".into(),
                Some(format!("add <input type=\"hidden\" bind=\"{row}.id\"> to the row")),
            ));
            told.push(l);
        }
        for (i, (n, row, f, pos)) in self.named.iter().enumerate() {
            if *row || self.named[..i].iter().any(|x| x.0 == *n) {
                self.faults.push(Fault::new(
                    f,
                    *pos,
                    "motion",
                    format!("two elements on this page would be named `{n}` in a transition, so the browser would skip it"),
                    Some("give the name to one of them".into()),
                ))
            }
        }
        self.p.file = file.into();
        let page = self.p.name.clone();
        let at = |to: String| if to.starts_with('/') { to } else { format!("{page}: {to}") };
        let mut found = vec![];
        posts_in(&self.p.ir, None, true, &mut found);
        let owner = |id: &String| found.iter().position(|f| matches!(f, Sent::Form { id: Some(i), .. } if i == id));
        let mut forms: BTreeMap<usize, (BTreeSet<String>, BTreeMap<String, bool>)> = BTreeMap::new();
        if found.iter().any(|f| matches!(f, Sent::Field { form, inside, file: true, .. } if form.as_ref().map_or(*inside, owner).is_some_and(|i| matches!(found[i], Sent::Form { files: false, .. })))) {
            self.faults.push(Fault::new(file, Pos::START, "form", "a file is chosen in a form that sends only its name".into(), Some("add enctype=\"multipart/form-data\" to the form".into())))
        }
        for (i, f) in found.iter().enumerate() {
            match f {
                Sent::Form { to, .. } => forms.entry(i).or_default().0.extend(to.iter().cloned().map(at)),
                Sent::Field { form, inside, name, must, .. } => {
                    if let Some(f) = form.as_ref().map_or(*inside, owner) {
                        *forms.entry(f).or_default().1.entry(name.clone()).or_default() |= must
                    }
                }
                Sent::Elsewhere { form, inside, to } => {
                    if let Some(f) = form.as_ref().map_or(*inside, owner) {
                        forms.entry(f).or_default().0.insert(at(to.clone()));
                    }
                }
            }
        }
        self.p.sends = forms
            .into_values()
            .flat_map(|(to, fields)| to.into_iter().map(move |action| Sends { action, fields: fields.clone() }))
            .collect();
        if !self.p.markdown {
            self.p.ir = join(std::mem::take(&mut self.p.ir))
        }
        if self.faults.is_empty() { Ok(self.p) } else { Err(self.faults) }
    }

    fn fault(&mut self, pos: Pos, code: &'static str, (text, help): (String, Option<String>)) {
        self.faults.push(Fault { file: self.file.clone(), pos, text, help, code })
    }
    /// A value passed to a component is at fault where it was passed, not where the component reads it.
    fn blame(&mut self, pos: Pos, code: &'static str, what: (String, Option<String>)) {
        let (file, pos) = self.used.last().cloned().unwrap_or((self.file.clone(), pos));
        let was = std::mem::replace(&mut self.file, file);
        self.fault(pos, code, what);
        self.file = was;
    }
    fn unnamed(&mut self, pos: Pos, what: (String, Option<String>)) {
        self.reported(pos, "a11y", what)
    }
    /// What a component's own markup gets wrong because of where a page put it is at fault in the page.
    fn reported(&mut self, pos: Pos, code: &'static str, what: (String, Option<String>)) {
        let page = self.p.file.clone();
        let own = if self.file == page { None } else { self.used.iter().rposition(|u| u.0 == page) };
        let (file, pos) = own.map_or((self.file.clone(), pos), |i| self.used[i].clone());
        let inside =
            own.and_then(|i| self.used.get(i + 1)).map(|(f, p)| format!(". It is at {f}:{}:{}", p.line, p.col)).unwrap_or_default();
        self.faults.push(Fault { file, pos, text: what.0, help: what.1.map(|h| h + &inside), code })
    }
    fn try_<T>(&mut self, pos: Pos, r: R<T>) -> Option<T> {
        r.map_err(|e| self.fault(pos, "expression", e)).ok()
    }
    fn part(&mut self, p: Part) -> usize {
        self.p.parts.push((p, self.scope.clone()));
        self.p.parts.len() - 1
    }
    fn stem(&self) -> String {
        self.file.split('.').next().unwrap().into()
    }
    fn needs(&mut self, module: &str, pos: Pos, what: &str) {
        if !self.set.modules.iter().any(|m| m == module) {
            self.fault(
                pos,
                "module",
                (
                    format!("{what} needs the `{module}` module, which this app does not install"),
                    Some(format!("add \"{module}\" to modules in surface.json")),
                ),
            )
        }
    }
    fn within<T>(&mut self, at: &At, a: &Args, f: impl FnOnce(&mut Self, &Args) -> T) -> T {
        let Some(s) = &at.from else { return f(self, a) };
        let was = std::mem::replace(&mut self.file, s.file.clone());
        let r = f(self, &s.args);
        self.file = was;
        r
    }

    fn class(&mut self, list: &str, pos: Pos, own: bool) -> Option<String> {
        let comp = self.stem();
        match self.set.css.resolve(&comp, list, own) {
            Ok((l, used, utils)) => {
                for c in used {
                    if let Some(d) = self.set.css.sheets[&comp].classes[&c].base.iter().find(|d| d.name == "view-transition-name") {
                        let n = d.css.split(':').nth(1).unwrap_or("").trim().trim_end_matches(';').to_string();
                        if n != "none" && n != "match-element" {
                            self.named.push((n, !self.rows.is_empty(), self.file.clone(), pos))
                        }
                    }
                    self.p.classes.push((comp.clone(), c));
                }
                self.p.utils.extend(utils);
                Some(l)
            }
            Err(e) => {
                self.fault(pos, "style", e);
                None
            }
        }
    }

    /// Replaces a component's names with what they stand for where it is used.
    fn sub(&mut self, e: Expr, a: &Args, pos: Pos) -> Option<Expr> {
        let Some(map) = &a.map else { return Some(e) };
        let mut bad: Option<(String, Option<String>)> = None;
        let out = expr::subst(&e, &mut |p| {
            if let Some(x) = map.get(&p[0]) {
                return Some(match x {
                    Expr::Path(q) => Expr::Path(q.iter().chain(&p[1..]).cloned().collect()),
                    x if p.len() == 1 => x.clone(),
                    _ => {
                        bad = Some((format!("`{}` has no fields", p[0]), None));
                        return None;
                    }
                });
            }
            let one = |l: &[String], n: usize| Some(Expr::Bool(p.get(n).is_some_and(|x| l.contains(x))));
            if p[0] == "given" {
                return one(&a.given, 1);
            }
            if p[0] == "parts" {
                return one(&a.parts, 1);
            }
            if p[0].starts_with(|c: char| c.is_uppercase()) {
                let asks = p.get(1).is_some_and(|x| x == "parts");
                return match a.outer.get(&p[0]) {
                    Some(Some(s)) if asks => one(&s.parts, 2),
                    Some(Some(s)) => s.map.get(p.get(1)?).cloned().or_else(|| {
                        bad = Some((format!("<{}> has no `{}`", p[0], p[1]), hint(&p[1], s.map.keys())));
                        None
                    }),
                    Some(None) => Some(if asks { Expr::Bool(false) } else { Expr::Str(String::new()) }),
                    None => {
                        bad = Some((
                            format!("this is read from <{}>, and nothing here is inside one", p[0]),
                            Some(format!("add reads=\"{}\" to the part if it may be used alone", p[0])),
                        ));
                        None
                    }
                };
            }
            bad = Some((
                format!("`{}` is not declared by this component", p[0]),
                hint(&p[0], map.keys()).or(Some(format!("add <param name=\"{}\">", p[0]))),
            ));
            None
        });
        if let Some(b) = bad {
            self.fault(pos, "component", b);
            return None;
        }
        Some(out)
    }

    fn asks(&mut self, e: &Expr) {
        match e {
            Expr::Bin("==" | "!=", a, b) => {
                for (a, b) in [(a, b), (b, a)] {
                    if let (Expr::Path(p), Expr::Str(s)) = (strip(a), strip(b)) {
                        let head = self.rows.iter().rev().find(|r| r.0 == p[0]).map(|r| pattern(&r.1)).unwrap_or(p[0].clone());
                        self.p.asks.insert((std::iter::once(head).chain(p[1..].iter().cloned()).collect::<Vec<_>>().join("."), s.clone()));
                    }
                }
            }
            Expr::Not(a) | Expr::As(a, _) | Expr::Show(a, _) => self.asks(a),
            Expr::Bin(_, a, b) => {
                self.asks(a);
                self.asks(b)
            }
            Expr::Cond(a, b, c) => {
                self.asks(a);
                self.asks(b);
                self.asks(c)
            }
            Expr::Concat(v) => v.iter().for_each(|x| self.asks(x)),
            _ => {}
        }
    }
    fn typed(&mut self, e: Expr, pos: Pos, env: &Env) -> Option<(Expr, Ty, bool)> {
        let t = self.try_(pos, env.ty(&e))?;
        let l = self.try_(pos, env.live(&e))?;
        self.asks(&e);
        let e = fold(e);
        varies(&e, &mut self.p.reads);
        Some((e, t, l))
    }
    fn parse(&mut self, s: &str, pos: Pos, env: &Env, a: &Args) -> Option<(Expr, Ty, bool)> {
        let e = self.try_(pos, expr::parse(s))?;
        let e = self.sub(e, a, pos)?;
        self.typed(e, pos, env)
    }

    /// Reads text with `{…}` in it. The type of each value decides how it is written for a reader or a machine.
    fn value(&mut self, s: &str, pos: Pos, env: &Env, a: &Args, mode: Mode) -> Option<(Expr, Ty, bool)> {
        let mut segs = vec![];
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            if i > 0 {
                segs.push(Expr::Str(rest[..i].into()))
            }
            let Some(j) = rest[i..].find('}') else {
                self.fault(pos, "expression", ("`{` is never closed".into(), None));
                return None;
            };
            let e = self.try_(pos, expr::parse(&rest[i + 1..i + j]))?;
            segs.push(self.sub(e, a, pos)?);
            rest = &rest[i + j + 1..];
        }
        if !rest.is_empty() {
            segs.push(Expr::Str(rest.into()))
        }
        let mode = if segs.len() > 1 && mode == Mode::Keep { Mode::Reader } else { mode };
        if mode != Mode::Keep {
            for x in &mut segs {
                let (t, live) = (self.try_(pos, env.ty(x))?, self.try_(pos, env.live(x))?);
                let form = match t {
                    Ty::Moment | Ty::Money if live => {
                        self.fault(
                            pos,
                            "reader",
                            (
                                format!("{} is written for the reader on the server, so a live view cannot print it", t.name()),
                                Some("keep it out of the `live` list".into()),
                            ),
                        );
                        return None;
                    }
                    Ty::Moment => Form::Moment(if mode == Mode::Reader { Look::Usual } else { Look::Iso }),
                    Ty::Money => Form::Money,
                    Ty::Int if mode == Mode::Reader && !live && !matches!(x, Expr::Int(_)) => Form::Number,
                    _ => continue,
                };
                *x = Expr::Show(x.clone().into(), form);
            }
        }
        let e = if segs.len() == 1 { segs.pop().unwrap() } else { Expr::Concat(segs) };
        self.typed(e, pos, env)
    }

    fn nodes(&mut self, ns: &[Node], env: &mut Env, a: &Args, pick: Option<&(Expr, bool)>) -> Vec<Ir> {
        let mut out = vec![];
        for n in ns {
            match n {
                Node::Text(t, pos) => {
                    if !t.contains('{') {
                        out.push(Ir::Text(t.clone()));
                        continue;
                    }
                    let Some((e, t, l)) = self.value(t, *pos, env, a, Mode::Reader) else { continue };
                    if t == Ty::View {
                        out.push(Ir::Drawn(e));
                        continue;
                    }
                    if !t.prints() {
                        self.fault(*pos, "expression", (format!("{} does not print as text", t.name()), None));
                        continue;
                    }
                    if l {
                        self.fault(
                            *pos,
                            "live-text",
                            (
                                "text that changes in the browser shares its element with other content".into(),
                                Some("give it an element of its own, such as <span>{…}</span>".into()),
                            ),
                        );
                        continue;
                    }
                    for e in match e {
                        Expr::Concat(v) => v,
                        e => vec![e],
                    } {
                        out.push(match e {
                            Expr::Str(s) => Ir::Text(s),
                            e => Ir::Print(e),
                        })
                    }
                }
                Node::El(e) => self.el(e, env, a, pick, &mut out),
            }
        }
        out
    }

    fn el(&mut self, e: &El, env: &mut Env, a: &Args, pick: Option<&(Expr, bool)>, out: &mut Vec<Ir>) {
        let set = self.set;
        if e.tag == "children" {
            let Some(up) = &a.up else {
                return self.fault(e.pos, "component", ("<children> has a meaning only inside a part".into(), None));
            };
            if a.kids.is_empty() {
                return out.extend(self.nodes(&e.kids, env, a, pick));
            }
            let was = std::mem::replace(&mut self.file, up.file.clone());
            out.extend(self.nodes(&a.kids, env, &up.args, pick));
            self.file = was;
            return;
        }
        if self.p.markdown && e.tag != "group" {
            return self.fault(
                e.pos,
                "markup",
                (
                    format!("<{}> has no meaning in markdown", e.tag),
                    Some("write markdown, with <group if=\"…\"> or <group each=\"…\"> around what varies".into()),
                ),
            );
        }
        let def = set.defs.get(&e.tag).filter(|d| !(d.is_tag() && d.file == self.file));
        if def.is_none() && e.tag.starts_with(|c: char| c.is_uppercase()) {
            return self.fault(
                e.pos,
                "component",
                (
                    format!("there is no component <{}>", e.tag),
                    hint(&e.tag, set.defs.keys()).or(Some("`cargo run -- parts` lists them".into())),
                ),
            );
        }
        let mut root = None;
        if def.is_none()
            && let Some(at) = e.get("live")
        {
            self.needs("live", at.pos, "a live view");
            let names: Vec<String> = at.val.clone().unwrap_or_default().split(',').map(|s| s.trim().to_string()).collect();
            for n in &names {
                match env.names.iter_mut().find(|x| x.0 == *n) {
                    Some(x) => {
                        x.2 = true;
                        self.p.live.push((n.clone(), x.1.clone()));
                        self.scope.push(n.clone())
                    }
                    None => {
                        let h = hint(n, env.names.iter().map(|x| &x.0));
                        self.fault(at.pos, "live", (format!("`{n}` is not a field of this component"), h))
                    }
                }
            }
            root = Some(names);
        }
        let mut when = None;
        if let Some(at) = e.get("if") {
            let Some(x) = self.try_(at.pos, expr::parse(at.val.as_deref().unwrap_or(""))) else { return };
            let Some(x) = self.sub(x, a, at.pos) else { return };
            if self.try_(at.pos, env.want(&x, &Ty::Bool)).is_none() {
                return;
            }
            let Some((x, _, l)) = self.typed(x, at.pos, env) else { return };
            match x {
                Expr::Bool(false) => return,
                Expr::Bool(true) => {}
                x => {
                    let id = l.then(|| self.part(Part::When(x.clone())));
                    when = Some((x, id))
                }
            }
        }
        let mut each = None;
        let mut mine = None;
        if let Some(at) = e.get("each") {
            let v = at.val.as_deref().unwrap_or("");
            let Some((n, l)) = v.split_once(" in ") else { return self.fault(at.pos, "each", ("each reads `item in list`".into(), None)) };
            let Some((x, t, live)) = self.parse(l, at.pos, env, a) else { return };
            let Ty::List(t) = t else { return self.fault(at.pos, "each", (format!("`{l}` is {}, not a list", t.name()), None)) };
            if live && !matches!(&*t, Ty::Struct(s) if s.fields.iter().any(|f| f.0 == "id" && f.1 == Ty::Str)) {
                return self.fault(
                    at.pos,
                    "each",
                    (
                        format!("{} has no `id`, so a row cannot keep its place when the list changes", t.name()),
                        Some("give the item an `id: String` field".into()),
                    ),
                );
            }
            let id = live.then(|| self.part(Part::Each(x.clone())));
            if live {
                self.posts.push((x.clone(), if posts(&e.kids, &format!("{}.", n.trim())) { String::new() } else { n.trim().into() }))
            }
            let mut row = n.trim().to_string();
            if let Some(map) = &a.map {
                self.fresh += 1;
                let made = format!("{row}_{}", self.fresh);
                let mut map = (**map).clone();
                map.insert(row, Expr::Path(vec![made.clone()]));
                row = made;
                mine = Some(Args { map: Some(Rc::new(map)), ..a.clone() });
            }
            self.rows.push((row.clone(), x.clone(), (*t).clone()));
            env.names.push((row.clone(), *t, live));
            if live {
                self.scope.push(row.clone())
            }
            each = Some((row, x, id));
        }
        let looped = each.is_some();
        let made = match def {
            Some(d) => self.expand(d.clone(), e, env, mine.as_ref().unwrap_or(a), pick, when.is_some()),
            None if e.tag == "group" => {
                for at in &e.attrs {
                    if at.name != "if" && at.name != "each" {
                        self.fault(at.pos, "markup", ("a group makes no element, so it takes only `if` and `each`".into(), None))
                    }
                }
                self.nodes(&e.kids, env, mine.as_ref().unwrap_or(a), pick)
            }
            None => vec![self.raw(e, env, mine.as_ref().unwrap_or(a), pick, root)],
        };
        if looped {
            self.rows.pop();
            let n = env.names.pop().unwrap();
            if n.2 {
                self.scope.pop();
            }
        }
        if when.is_none() && each.is_none() {
            return out.extend(made);
        }
        let mut made = made;
        if let [Ir::El(t)] = made.as_mut_slice()
            && t.when.is_none()
            && t.each.is_none()
        {
            (t.when, t.each) = (when, each);
            return out.extend(made);
        }
        if when.as_ref().is_some_and(|w| w.1.is_some()) || each.as_ref().is_some_and(|w| w.2.is_some()) {
            return self.fault(
                e.pos,
                "live",
                ("what comes and goes in the browser has to be one element".into(), Some("put it inside a <div>".into())),
            );
        }
        out.push(Ir::Group(when.map(|w| w.0), each.map(|x| (x.0, x.1)), made));
    }

    fn accepts(&self, d: &Def, n: &str) -> bool {
        if ["data-", "aria-", "on-"].iter().any(|p| n.starts_with(p)) {
            return d.tops().next().is_some();
        }
        d.tops().any(|t| match self.set.defs.get(&t.tag).filter(|x| x.name != d.name && x.file != d.file || !x.is_tag()) {
            Some(x) => x.param(n).is_some() || self.accepts(x, n),
            None => parts::known(&t.tag, n),
        })
    }
    fn fits(&mut self, x: &Expr, vs: &[String], env: &Env) -> Result<(), (String, Option<String>)> {
        match x {
            Expr::Str(s) => {
                if vs.contains(s) {
                    Ok(())
                } else {
                    Err((format!("`{s}`"), hint(s, vs)))
                }
            }
            Expr::Cond(_, a, b) => {
                self.fits(a, vs, env)?;
                self.fits(b, vs, env)
            }
            x => match env.ty(x)? {
                Ty::Enum(_, ws) => match ws.iter().find(|w| !vs.contains(w)) {
                    None => Ok(()),
                    Some(w) => Err((format!("`{w}`"), Some("choose a value for each case, as in {x == 'a' ? 'b' : 'c'}".into()))),
                },
                t => Err((t.name(), Some("choose between its values here".into()))),
            },
        }
    }
    fn arg(&mut self, d: &Def, p: &Param, at: &At, env: &Env, a: &Args) -> Option<Expr> {
        let wrong =
            |got: String, help: Option<String>| (format!("`{}` of <{}> takes {}, and this is {got}", p.name, d.name, p.takes.name()), help);
        let Some(v) = &at.val else {
            if p.takes == Takes::Bool {
                return Some(Expr::Bool(true));
            }
            self.fault(at.pos, "component", wrong("empty".into(), None));
            return None;
        };
        if p.takes == Takes::Bool && (v == "true" || v == "false") {
            return Some(Expr::Bool(v == "true"));
        }
        let (x, t, _) = self.value(v, at.pos, env, a, Mode::Keep)?;
        if let Takes::Values(vs) = &p.takes {
            return match self.fits(&x, vs, env) {
                Ok(()) => Some(Expr::As(x.into(), Ty::Enum(p.name.clone(), vs.clone()))),
                Err((got, help)) => {
                    let h = help.or(Some(format!("it is one of {}", p.takes.name())));
                    self.fault(at.pos, "component", wrong(got, h));
                    None
                }
            };
        }
        let ok = match (&p.takes, &t) {
            (Takes::Text, t) => t.prints(),
            (Takes::Number, Ty::Int)
            | (Takes::Bool, Ty::Bool)
            | (Takes::List, Ty::List(_))
            | (Takes::Moment, Ty::Moment)
            | (Takes::Money, Ty::Money)
            | (Takes::View, Ty::View) => true,
            _ => false,
        };
        if !ok {
            self.fault(at.pos, "component", wrong(t.name(), None));
            return None;
        }
        Some(x)
    }
    fn id(&mut self, pos: Pos) -> Expr {
        self.ids += 1;
        let mut v = vec![Expr::Str(format!("{}-{}", self.p.name, self.ids))];
        for (n, _, t) in self.rows.clone() {
            v.push(Expr::Str("-".into()));
            match &t {
                Ty::Struct(s) if s.fields.iter().any(|f| f.0 == "id" && f.1 == Ty::Str) => v.push(Expr::Path(vec![n, "id".into()])),
                Ty::Str | Ty::Enum(..) | Ty::Int => v.push(Expr::Path(vec![n])),
                t => self.fault(
                    pos,
                    "component",
                    (
                        format!("this needs a name of its own in each row, and {} has no `id`", t.name()),
                        Some("give the item an `id: String` field, or pass id=\"…\"".into()),
                    ),
                ),
            }
        }
        fold(Expr::Concat(v))
    }

    fn expand(&mut self, d: Rc<Def>, e: &El, env: &mut Env, a: &Args, pick: Option<&(Expr, bool)>, maybe: bool) -> Vec<Ir> {
        if self.depth > 24 {
            self.fault(e.pos, "component", (format!("<{}> contains itself", d.name), None));
            return vec![];
        }
        self.p.comps.push(d.stem.clone());
        let here = Rc::new(Scope { args: a.clone(), file: self.file.clone() });
        let piece = d.name.contains('.');
        let around = |me: &Self, n: &str| me.around.iter().rposition(|x| x.name == n);
        let mut outer = HashMap::new();
        for n in &d.reads {
            outer.insert(n.clone(), around(self, n).map(|i| self.around[i].shared.clone()));
        }
        if piece {
            let at_root = around(self, d.root());
            let alone = d
                .params
                .iter()
                .any(|p| p.default.as_deref().is_some_and(|x| x.contains(&format!("{{{}.", d.root()))) && e.get(&p.name).is_some());
            match at_root {
                Some(i) => {
                    if d.once && !maybe && self.around[i].seen.iter().any(|s| s.0 == d.name && !s.1) {
                        self.fault(e.pos, "component", (format!("this <{}> already has a <{}>", d.root(), d.name), None))
                    }
                    self.around[i].seen.push((d.name.clone(), maybe));
                    outer.insert(d.root().into(), Some(self.around[i].shared.clone()));
                }
                None if !alone && !(d.reads.is_empty() && self.alone.iter().any(|r| r == d.root())) => {
                    let by = d
                        .params
                        .iter()
                        .find(|p| p.default.as_deref().is_some_and(|x| x.contains(&format!("{{{}.", d.root()))))
                        .map(|p| format!(", or pass `{}`", p.name))
                        .unwrap_or_default();
                    self.fault(e.pos, "component", (format!("<{}> goes inside <{}>", d.name, d.root()), Some(format!("move it in{by}"))));
                    return vec![];
                }
                None => {}
            }
        }
        let stands = piece && around(self, d.root()).is_none();
        let mut parts = vec![];
        if !piece && !d.is_tag() {
            present(&e.kids, &d.name, self.set, &mut parts, 0)
        }
        let given = Rc::new(
            e.attrs
                .iter()
                .map(|x| x.name.clone())
                .filter(|n| n != "if" && n != "each")
                .chain((!e.kids.is_empty()).then(|| "children".to_string()))
                .collect::<Vec<_>>(),
        );
        let mut map: HashMap<String, Expr> = HashMap::new();
        let mut on: Vec<At> = vec![];
        let mut ok = true;
        for at in e.attrs.iter().filter(|x| x.name != "if" && x.name != "each") {
            if let Some(p) = d.param(&at.name) {
                match self.within(at, a, |c, a| c.arg(&d, p, at, env, a)) {
                    Some(x) => {
                        map.insert(p.name.clone(), x);
                    }
                    None => ok = false,
                }
            } else if self.accepts(&d, &at.name) {
                on.push(At { from: at.from.clone().or(Some(here.clone())), ..at.clone() })
            } else {
                let have: Vec<String> = d.params.iter().map(|p| p.name.clone()).collect();
                let h = hint(&at.name, &have).or((!have.is_empty()).then(|| format!("it takes {}", have.join(", "))));
                self.within(at, a, |c, _| c.fault(at.pos, "component", (format!("<{}> has no parameter `{}`", d.name, at.name), h)));
                ok = false;
            }
        }
        let mut b = Args { map: None, given, parts: Rc::new(parts), outer: Rc::new(outer), kids: e.kids.clone(), up: Some(here.clone()) };
        let was = std::mem::replace(&mut self.file, d.file.clone());
        for p in &d.params {
            if map.contains_key(&p.name) || e.get(&p.name).is_some() {
                continue;
            }
            let x = match &p.default {
                _ if p.auto => Some(self.id(e.pos)),
                Some(s) if s.contains('{') => {
                    b.map = Some(Rc::new(map.clone()));
                    self.value(s, p.pos, env, &b, Mode::Keep).map(|x| x.0)
                }
                Some(s) => Some(match &p.takes {
                    Takes::Bool => Expr::Bool(s == "true"),
                    Takes::Number => Expr::Int(s.parse().unwrap_or(0)),
                    Takes::Values(vs) => Expr::As(Expr::Str(s.clone()).into(), Ty::Enum(p.name.clone(), vs.clone())),
                    _ => Expr::Str(s.clone()),
                }),
                None => {
                    let f = std::mem::replace(&mut self.file, was.clone());
                    self.fault(
                        e.pos,
                        "component",
                        (format!("<{}> needs `{}`", d.name, p.name), Some(format!("it takes {}", p.takes.name()))),
                    );
                    self.file = f;
                    None
                }
            };
            match x {
                Some(x) => {
                    map.insert(p.name.clone(), x);
                }
                None => ok = false,
            }
        }
        for (n, v, pos) in &d.lets {
            b.map = Some(Rc::new(map.clone()));
            match self.value(v, *pos, env, &b, Mode::Keep) {
                Some(x) => {
                    map.insert(n.clone(), x.0);
                }
                None => ok = false,
            }
        }
        if !ok {
            self.file = was;
            return vec![];
        }
        let bare = d.is_tag() && matches!(map.get("kind").map(strip), Some(Expr::Str(k)) if k == "bare");
        if !piece && !d.is_tag() {
            self.around.push(Around {
                name: d.name.clone(),
                shared: Rc::new(Shared { map: map.clone(), parts: b.parts.to_vec() }),
                seen: vec![],
            })
        }
        b.map = Some(Rc::new(map));
        for at in &mut on {
            at.outside |= !bare
        }
        let kids: Vec<Node> = d
            .kids
            .iter()
            .map(|n| match n {
                Node::El(t) if t.tag != "children" && !on.is_empty() => {
                    let mut t = t.clone();
                    t.attrs.extend(on.iter().cloned());
                    Node::El(t)
                }
                n => n.clone(),
            })
            .collect();
        self.depth += 1;
        self.used.push((was.clone(), e.pos));
        if stands {
            self.alone.push(d.root().into())
        }
        let made = self.nodes(&kids, env, &b, pick);
        if stands {
            self.alone.pop();
        }
        self.depth -= 1;
        self.used.pop();
        self.file = was;
        if !piece && !d.is_tag() {
            let seen = self.around.pop().unwrap().seen;
            for p in self.set.defs.values().filter(|p| p.required && p.root() == d.name && p.name != d.name) {
                if !seen.iter().any(|s| s.0 == p.name) {
                    self.fault(
                        e.pos,
                        "component",
                        (format!("<{}> needs a <{}>", d.name, p.name), (!p.about.is_empty()).then(|| p.about.clone())),
                    )
                }
            }
        }
        made
    }

    fn raw(&mut self, e: &El, env: &mut Env, a: &Args, pick: Option<&(Expr, bool)>, root: Option<Vec<String>>) -> Ir {
        let set = self.set;
        if !parts::TAGS.contains(&e.tag.as_str()) && !e.tag.contains('-') {
            self.fault(e.pos, "markup", (format!("<{}> is not an element", e.tag), hint(&e.tag, parts::TAGS)))
        }
        if self.paragraph && ENDS_A_PARAGRAPH.contains(&e.tag.as_str()) {
            self.reported(
                e.pos,
                "markup",
                (format!("a browser ends the <p> where this <{}> starts", e.tag), Some("use a <div> in place of the <p>".into())),
            )
        }
        let island = e.tag.contains('-');
        let mut t = Tag { tag: e.tag.clone(), ..Default::default() };
        if root.is_some() {
            t.islands = vec!["live".into(), self.p.name.clone()];
            t.idle = true;
            t.root = root
        }
        if island {
            if set.islands.contains_key(&e.tag) {
                self.islands.push(Island { name: e.tag.clone(), have: vec![] });
                t.islands.push(e.tag.clone());
                self.p.islands.insert(e.tag.clone());
            } else {
                self.fault(
                    e.pos,
                    "island",
                    (
                        format!("no module defines <{}>", e.tag),
                        hint(&e.tag, set.islands.keys()).or(Some(format!("add {}.ts beside the view", e.tag))),
                    ),
                )
            }
            if !self.rows.is_empty() && self.scope.is_empty() && !self.p.markdown {
                self.p.notes.push(Fault::new(
                    &self.file,
                    e.pos,
                    "note",
                    format!("every row of this list starts its own <{}>", e.tag),
                    Some("one outside the list can serve every row".into()),
                ))
            }
        }
        let mut inner = None;
        for at in &e.attrs {
            if matches!(at.name.as_str(), "live" | "if" | "each") {
                continue;
            }
            let known = island && parts::known("div", &at.name) || parts::known(&e.tag, &at.name);
            let held = at.name != "class" && (t.plain.iter().any(|x| x.0 == at.name) || t.attrs.iter().any(|x| x.0 == at.name));
            let text = at.val.clone();
            let kind = e
                .attrs
                .iter()
                .find(|x| x.name == "type")
                .and_then(|x| x.val.clone())
                .map(|v| {
                    if v.contains('{') {
                        self.within(e.get("type").unwrap(), a, |c, a| c.value(&v, at.pos, env, a, Mode::Machine))
                            .map(|x| pattern(&x.0))
                            .unwrap_or_default()
                    } else {
                        v
                    }
                })
                .unwrap_or_default();
            self.within(at, a, |c, a| {
                if held {
                    return c.fault(
                        at.pos,
                        "component",
                        (
                            format!("the component already sets `{}` on its <{}>", at.name, e.tag),
                            Some("leave it out, or declare a parameter for it".into()),
                        ),
                    );
                }
                if !known && !at.name.starts_with("on") {
                    return c.fault(
                        at.pos,
                        "markup",
                        (format!("<{}> has no attribute `{}`", e.tag, at.name), hint(&at.name, parts::takes(&e.tag))),
                    );
                }
                if at.name == "bind" {
                    if let Some(x) = c.bind(e, &kind, at, env, a, &mut t) {
                        inner = Some(x)
                    }
                    return;
                }
                c.attr(e, at, text.as_deref(), env, a, &mut t)
            });
        }
        let (mut kids, mut ka, mut kf) = (e.kids.clone(), a.clone(), self.file.clone());
        while let ([Node::El(c)], Some(up), false) = (kids.as_slice(), ka.up.clone(), ka.kids.is_empty())
            && c.tag == "children"
        {
            (kids, kf, ka) = (ka.kids.clone(), up.file.clone(), up.args.clone())
        }
        self.labels += (e.tag == "label") as usize;
        let was = std::mem::replace(&mut self.file, kf);
        if let [Node::Text(s, pos)] = kids.as_slice()
            && s.contains('{')
        {
            if let Some((x, ty, live)) = self.value(s, *pos, env, &ka, Mode::Reader) {
                if !ty.prints() && ty != Ty::View {
                    self.fault(*pos, "expression", (format!("{} does not print as text", ty.name()), None))
                }
                if ty == Ty::View {
                    t.kids.push(Ir::Drawn(x))
                } else if live {
                    let id = self.part(Part::Text(x.clone()));
                    t.parts.push(id);
                    t.live_text = Some(x)
                } else {
                    t.kids.push(match x {
                        Expr::Str(s) => Ir::Text(s),
                        x => Ir::Print(x),
                    })
                }
            }
        } else {
            let outside = self.paragraph;
            self.paragraph = e.tag == "p" || outside && !["button", "td", "th", "caption", "object"].contains(&e.tag.as_str());
            t.kids = self.nodes(&kids, env, &ka, inner.as_ref().or(pick));
            self.paragraph = outside
        }
        self.file = was;
        if island && let Some(i) = self.islands.pop_if(|i| i.name == e.tag) {
            if let Some(m) = set.islands[&i.name].1.iter().find(|p| !i.have.contains(p)) {
                self.fault(
                    e.pos,
                    "island",
                    (
                        format!("<{}> reads a part named `{m}`, which this markup lacks", i.name),
                        Some(format!("add data-part=\"{m}\" to the element it works on")),
                    ),
                )
            }
            if let Some(o) = self.islands.last_mut() {
                o.have.extend(i.have)
            }
        }
        if e.tag == "button" && !named(&t) {
            self.unnamed(e.pos, ("this button has no name".into(), Some("give it text or an aria-label".into())))
        }
        let has = |n: &str| t.plain.iter().any(|x| x.0 == n) || t.attrs.iter().any(|x| x.0 == n);
        let quiet = |n: &str| t.plain.iter().any(|x| x.0 == "type" && x.1.as_deref() == Some(n));
        if matches!(e.tag.as_str(), "input" | "select" | "textarea")
            && !quiet("hidden")
            && !has("aria-label")
            && !has("aria-labelledby")
            && self.labels == 0
            && !self.around.iter().any(|x| x.name == "Field" && x.shared.parts.iter().any(|p| p == "Label"))
        {
            self.unnamed(
                e.pos,
                (
                    format!("this <{}> has no name", e.tag),
                    Some("put it in a <Field> with a <Field.Label>, in a <label>, or give it an aria-label".into()),
                ),
            )
        }
        self.labels -= (e.tag == "label") as usize;
        if e.tag == "option"
            && let Some((x, _)) = pick
        {
            t.bind = Some((x.clone(), Kind::Pick, false))
        }
        Ir::El(Box::new(t))
    }

    fn bind(&mut self, e: &El, kind: &str, at: &At, env: &Env, a: &Args, t: &mut Tag) -> Option<(Expr, bool)> {
        let pos = at.pos;
        let (x, ty, l) = self.parse(at.val.as_deref().unwrap_or(""), pos, env, a)?;
        let Expr::Path(p) = &x else {
            self.fault(pos, "bind", ("bind takes a field, not an expression".into(), None));
            return None;
        };
        let k = match (e.tag.as_str(), kind, &ty) {
            ("input", "checkbox", Ty::Bool) => Kind::Check,
            ("input", "checkbox", Ty::List(_)) => Kind::Member,
            ("input", "radio", Ty::Str | Ty::Enum(..)) => Kind::Choice,
            ("select", _, Ty::Str | Ty::Enum(..)) => Kind::Pick,
            ("input" | "textarea", _, Ty::Str) => Kind::Text,
            ("input", "number", Ty::Int) => Kind::Int,
            _ => {
                self.fault(
                    pos,
                    "bind",
                    (
                        format!(
                            "<{}{}> cannot hold {}",
                            e.tag,
                            if kind.is_empty() { String::new() } else { format!(" type=\"{kind}\"") },
                            ty.name()
                        ),
                        None,
                    ),
                );
                return None;
            }
        };
        let mut segs = vec![];
        let mut path = p.clone();
        while let Some((_, l, _)) = self.rows.iter().rev().find(|r| r.0 == path[0]) {
            segs.insert(0, Expr::Str(format!("].{}", path[1..].join("."))));
            segs.insert(0, Expr::Path(vec![path[0].clone(), "id".into()]));
            let Expr::Path(q) = l else { break };
            path = q.clone();
            segs.insert(0, Expr::Str("[".into()));
        }
        segs.insert(0, Expr::Str(path[1..].join(".")));
        match fold(Expr::Concat(segs)) {
            Expr::Str(s) => t.plain.push(("name".into(), Some(s))),
            n => {
                if l {
                    let id = self.part(Part::Attr("name".into(), n.clone()));
                    t.parts.push(id)
                }
                t.attrs.push(("name".into(), n, l))
            }
        }
        if l {
            let id = self.part(Part::Bind(x.clone(), k));
            t.parts.push(id)
        }
        t.bind = Some((x.clone(), k, l));
        (k == Kind::Pick).then_some((x, l))
    }

    fn attr(&mut self, e: &El, at: &At, v: Option<&str>, env: &Env, a: &Args, t: &mut Tag) {
        let (n, pos) = (at.name.as_str(), at.pos);
        let feature = |c: &mut Self, t: &mut Tag, module: &str, idle: bool| {
            c.needs(module, pos, &format!("`{n}`"));
            t.islands.push(module.into());
            t.idle |= idle
        };
        match n {
            "class" => match v {
                Some(v) if v.contains('{') => self.fault(
                    pos,
                    "style",
                    (
                        "a class list is fixed, so the stylesheet can be checked".into(),
                        Some("print the state as an attribute, such as data-state=\"{…}\", and style that".into()),
                    ),
                ),
                v => {
                    if let Some(l) = self.class(v.unwrap_or(""), pos, !at.outside) {
                        match t.plain.iter_mut().find(|x| x.0 == "class") {
                            Some((_, Some(c))) => {
                                c.push(' ');
                                c.push_str(&l)
                            }
                            _ => t.plain.push(("class".into(), Some(l))),
                        }
                    }
                }
            },
            "style" => self.fault(
                pos,
                "security",
                ("an inline style is refused by the page's policy".into(), Some("put it in the component's stylesheet".into())),
            ),
            "unsaved" => {
                feature(self, t, "unsaved", true);
                t.plain.push(("data-unsaved".into(), None))
            }
            "filter" => {
                feature(self, t, "filter", false);
                t.plain.push(("data-auto".into(), None))
            }
            "guess" => {
                self.needs("guess", pos, "`guess`");
                if !matches!(v, None | Some("" | "change")) {
                    return self.fault(
                        pos,
                        "markup",
                        (
                            "`guess` is either alone or \"change\"".into(),
                            Some("guess=\"change\" sends the form when a choice in it changes".into()),
                        ),
                    );
                }
                t.plain.push(("data-guess".into(), v.map(String::from)))
            }
            "version" | "into" | "at" | "move" | "gone" | "region" => {
                self.print(e, &format!("data-{n}"), n, v.unwrap_or(""), pos, env, a, t)
            }
            "enctype" if v == Some("multipart/form-data") => {
                self.needs("upload", pos, "a form with files");
                t.plain.push((n.into(), v.map(String::from)))
            }
            "native" => t.plain.push(("data-native".into(), None)),
            "refresh" | "from" | "draft" | "stream" => {
                let opens = ["popovertarget", "commandfor"].iter().any(|x| e.get(x).is_some());
                let own = e.get("data-load").is_some();
                feature(
                    self,
                    t,
                    match n {
                        "from" if opens => "later",
                        "from" => "fill",
                        n => n,
                    },
                    !(own || n == "from" && opens),
                );
                self.print(e, &format!("data-{n}"), n, v.unwrap_or(""), pos, env, a, t)
            }
            "data-part" => {
                if let (Some(i), Some(v)) = (self.islands.last_mut(), v) {
                    i.have.push(v.into())
                }
                t.plain.push((n.into(), v.map(String::from)))
            }
            _ if n.starts_with("on-") && self.scope.is_empty() => {
                let f = v.unwrap_or("").trim_end_matches("()");
                let set = self.set;
                match self.islands.last().map(|i| (i.name.clone(), &set.islands[&i.name].0)) {
                    None => self.fault(
                        pos,
                        "island",
                        (format!("`{n}` has nothing to run it here"), Some("put it inside a live form or an island".into())),
                    ),
                    Some((i, Some(acts))) if !acts.iter().any(|a| a == f) => {
                        self.fault(pos, "island", (format!("<{i}> has no `{f}`"), near_act(f, acts)))
                    }
                    Some(_) => t.plain.push(("data-on".into(), Some(format!("{}:{f}", &n[3..])))),
                }
            }
            _ if n.starts_with("on-") => {
                let Some(act) = self.try_(pos, expr::parse_act(v.unwrap_or(""))) else { return };
                let mut ok = true;
                let mut s = |c: &mut Self, e: Expr| {
                    c.sub(e, a, pos).unwrap_or_else(|| {
                        ok = false;
                        Expr::Bool(false)
                    })
                };
                let act = match act {
                    Act::Set(l, r) => Act::Set(s(self, l), s(self, r)),
                    Act::Push(l) => Act::Push(s(self, l)),
                    Act::Remove(l, i) => Act::Remove(s(self, l), s(self, i)),
                    Act::Move(l, i, k) => Act::Move(s(self, l), s(self, i), k),
                    Act::Own(f, v) => Act::Own(f, v.into_iter().map(|x| s(self, x)).collect()),
                };
                if !ok {
                    return;
                }
                let mut shape = None;
                if let Act::Push(l) | Act::Remove(l, _) | Act::Move(l, ..) = &act {
                    self.moved.push((l.clone(), self.file.clone(), pos))
                }
                let ok = match &act {
                    Act::Set(l, r) => env.live(l).and_then(|_| env.ty(l)).and_then(|t| env.want(r, &t)),
                    Act::Push(l) => env.ty(l).and_then(|t| match t {
                        Ty::List(t) => {
                            if let Ty::Struct(s) = *t {
                                shape = Some(s)
                            }
                            Ok(())
                        }
                        t => Err((format!("{} is not a list", t.name()), None)),
                    }),
                    Act::Remove(l, i) | Act::Move(l, i, _) => env.ty(l).and_then(|t| match t {
                        Ty::List(t) => env.want(i, &t),
                        t => Err((format!("{} is not a list", t.name()), None)),
                    }),
                    Act::Own(f, v) => {
                        if self.own.contains(f) {
                            self.p.own.push(f.clone());
                            v.iter().try_for_each(|x| env.ty(x).map(|_| ()))
                        } else {
                            Err((
                                format!("this component's .ts exports no `{f}`"),
                                hint(f, &self.own).or(Some(format!("add `export const {f} = (draft) => …` beside the view"))),
                            ))
                        }
                    }
                };
                if self.try_(pos, ok).is_some() {
                    let id = self.part(Part::On(n[3..].into(), Box::new(act), shape));
                    t.parts.push(id)
                }
            }
            _ if n.starts_with("on") && n.len() > 2 => self.fault(
                pos,
                "security",
                (format!("`{n}` is an inline handler, which the page's policy refuses"), Some(format!("write on-{}=\"…\"", &n[2..]))),
            ),
            _ => match v {
                None => t.plain.push((n.into(), None)),
                Some(v) => self.print(e, n, n, v, pos, env, a, t),
            },
        }
        if n == "aria-keyshortcuts" {
            self.needs("shortcuts", pos, "a keyboard shortcut")
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn print(&mut self, e: &El, out: &str, n: &str, v: &str, pos: Pos, env: &Env, a: &Args, t: &mut Tag) {
        let link = LINKS.contains(&n) || e.tag == "use" && n == "href";
        let mode = if TOLD.contains(&n) { Mode::Reader } else { Mode::Machine };
        let Some((mut x, ty, l)) = self.value(v, pos, env, a, mode) else { return };
        if matches!(ty, Ty::List(_) | Ty::Struct(_) | Ty::View | Ty::Wrong) {
            return self.fault(pos, "expression", (format!("{} does not print as text", ty.name()), None));
        }
        if link {
            let Some(y) = self.link(x, l, pos, env) else { return };
            x = y
        }
        if n.starts_with("data-") {
            let s = self.stem();
            self.p.states.push((
                s,
                n.into(),
                match (&x, &ty) {
                    (Expr::Str(s), _) => vec![s.clone()],
                    (_, Ty::Enum(_, vs)) => vs.clone(),
                    _ => vec!["*".into()],
                },
            ))
        }
        match x {
            Expr::Str(s) if s.is_empty() && !n.starts_with("data-") && n != "value" && n != "alt" => {}
            Expr::Str(s) => t.plain.push((out.into(), Some(s))),
            Expr::Bool(b) if n.starts_with("aria-") || n.starts_with("data-") => t.plain.push((out.into(), Some(b.to_string()))),
            Expr::Bool(b) => {
                if b {
                    t.plain.push((out.into(), None))
                }
            }
            x => {
                if l {
                    let id = self.part(Part::Attr(out.into(), x.clone()));
                    t.parts.push(id)
                }
                t.attrs.push((out.into(), x, l))
            }
        }
    }

    /// A link has to start with something the author wrote, or have its scheme checked as it renders.
    fn link(&mut self, x: Expr, live: bool, pos: Pos, env: &Env) -> Option<Expr> {
        let first = match &x {
            Expr::Str(s) => Some(s.clone()),
            Expr::Concat(v) => match &v[0] {
                Expr::Str(s) if s.contains(['/', '?', '#', ':']) => Some(s.clone()),
                _ => None,
            },
            _ => None,
        };
        let Some(s) = first else {
            if live {
                self.fault(
                    pos,
                    "security",
                    ("a link that changes in the browser has to start with a written path".into(), Some("write it as /path/{…}".into())),
                );
                return None;
            }
            return Some(Expr::Show(x.into(), Form::Link));
        };
        if !expr::safe(&s) {
            self.blame(
                pos,
                "security",
                (
                    format!("`{}` could run a script", s.split(':').next().unwrap_or(&s)),
                    Some("a link may use https, mailto or tel, or start with /".into()),
                ),
            );
            return None;
        }
        let Some(rest) = s.strip_prefix("/assets/") else {
            return Some(match x {
                Expr::Concat(v) => Expr::Concat(
                    v.into_iter()
                        .map(|x| match x {
                            x @ Expr::Str(_) => x,
                            x => Expr::Show(x.into(), Form::Encoded),
                        })
                        .collect(),
                ),
                x => x,
            });
        };
        let (file, mark) = rest.split_once('#').map_or((rest, None), |(f, m)| (f, Some(m.to_string())));
        let Some(real) = self.set.assets.get(file) else {
            let h = hint(file, self.set.assets.keys());
            self.fault(pos, "asset", (format!("there is no file `{file}`"), h));
            return None;
        };
        if let (Some(have), Some(m)) = (self.set.sprites.get(file), &mark)
            && !have.is_empty()
        {
            let named = match &x {
                Expr::Concat(v) if v.len() == 2 && m.is_empty() => values(&v[1], env),
                Expr::Concat(_) => None,
                _ => Some(vec![m.clone()]),
            };
            let Some(named) = named else {
                self.blame(
                    pos,
                    "component",
                    (
                        format!("nothing says which symbols of {file} this can be, so none can be left out or found missing"),
                        Some("give the field a type that lists them, made with view::names!".into()),
                    ),
                );
                return None;
            };
            for m in named {
                if !have.contains(&m) {
                    let h = hint(&m, have).or(Some(format!("add its <symbol> to {file}")));
                    self.blame(pos, "component", (format!("{file} has no `{m}`"), h));
                    return None;
                }
                self.p.symbols.insert((file.to_string(), m));
            }
        }
        let made = Expr::Str(format!("/assets/{real}{}", mark.map(|m| format!("#{m}")).unwrap_or_default()));
        Some(match x {
            Expr::Concat(mut v) => {
                v[0] = made;
                Expr::Concat(v)
            }
            _ => made,
        })
    }
}

/// `form` names a form elsewhere on the page, and `inside` is the one around it.
enum Sent {
    Form { id: Option<String>, to: Vec<String>, files: bool },
    Field { form: Option<String>, inside: Option<usize>, name: String, must: bool, file: bool },
    Elsewhere { form: Option<String>, inside: Option<usize>, to: String },
}
fn posts_in(ns: &[Ir], inside: Option<usize>, sure: bool, out: &mut Vec<Sent>) {
    let shape = |t: &Tag, n: &str| {
        t.plain
            .iter()
            .find(|a| a.0 == n)
            .map(|a| a.1.clone().unwrap_or_default())
            .or_else(|| t.attrs.iter().find(|a| a.0 == n).map(|a| fixed(&a.1)))
    };
    for n in ns {
        match n {
            Ir::Group(w, e, k) => posts_in(k, inside, sure && w.is_none() && e.is_none(), out),
            Ir::El(t) => {
                let sure = sure && t.when.is_none() && t.each.is_none();
                if t.tag == "form" {
                    let posts = shape(t, "method").as_deref() == Some("post");
                    if posts {
                        out.push(Sent::Form {
                            files: shape(t, "enctype").as_deref() == Some("multipart/form-data"),
                            id: shape(t, "id"),
                            to: std::iter::once(shape(t, "action").unwrap_or_default()).chain(shape(t, "data-draft")).collect(),
                        })
                    }
                    let form = posts.then(|| out.len() - 1);
                    posts_in(&t.kids, form, true, out);
                    continue;
                }
                if matches!(t.tag.as_str(), "input" | "select" | "textarea" | "button") {
                    let form = shape(t, "form");
                    if let Some(name) = shape(t, "name") {
                        out.push(Sent::Field {
                            form: form.clone(),
                            inside,
                            name,
                            must: sure && shape(t, "required").is_some(),
                            file: shape(t, "type").as_deref() == Some("file"),
                        })
                    }
                    if let Some(to) = shape(t, "formaction") {
                        out.push(Sent::Elsewhere { form, inside, to })
                    }
                }
                posts_in(&t.kids, inside, sure, out)
            }
            _ => {}
        }
    }
}

fn strip(e: &Expr) -> &Expr {
    match e {
        Expr::As(x, _) => strip(x),
        x => x,
    }
}
fn near_act(f: &str, acts: &[String]) -> Option<String> {
    crate::near(f, acts).map(|h| format!("did you mean `{h}()`?")).or(Some(if acts.is_empty() {
        "its function returns no actions".into()
    } else {
        format!("it has {}", acts.join(", "))
    }))
}

/// Everything an expression can print, when its type or its source says so.
fn values(e: &Expr, env: &Env) -> Option<Vec<String>> {
    match e {
        Expr::Str(s) => Some(vec![s.clone()]),
        Expr::Cond(_, a, b) => Some([values(a, env)?, values(b, env)?].concat()),
        Expr::Show(x, _) => values(x, env),
        Expr::As(x, t) => values(x, env).or_else(|| if let Ty::Enum(_, vs) = t { Some(vs.clone()) } else { None }),
        x => match env.ty(x) {
            Ok(Ty::Enum(_, vs)) => Some(vs),
            _ => None,
        },
    }
}

/// What an expression prints, with `*` for whatever the data decides.
fn pattern(e: &Expr) -> String {
    match strip(e) {
        Expr::Str(s) => s.clone(),
        Expr::Path(p) => p.join("."),
        Expr::Concat(v) => v
            .iter()
            .map(|x| match x {
                Expr::Str(s) => s.clone(),
                _ => "*".into(),
            })
            .collect(),
        Expr::Show(x, _) => pattern(x),
        _ => "*".into(),
    }
}
fn fixed(e: &Expr) -> String {
    match strip(e) {
        Expr::Show(x, _) => fixed(x),
        Expr::Path(_) => "*".into(),
        x => pattern(x),
    }
}
fn varies(e: &Expr, o: &mut BTreeSet<&'static str>) {
    match e {
        Expr::Show(x, k) => {
            match k {
                Form::Moment(Look::Iso) | Form::Link | Form::Encoded => {}
                Form::Moment(Look::Ago) => {
                    o.insert("now");
                }
                Form::Moment(_) => {
                    o.insert("zone");
                    o.insert("language");
                }
                _ => {
                    o.insert("language");
                }
            }
            varies(x, o)
        }
        Expr::Call(x, m, v) => {
            match m.as_str() {
                "ago" => {
                    o.insert("now");
                }
                "date" | "time" | "usual" | "day" | "short" => {
                    o.insert("zone");
                    o.insert("language");
                }
                "count" => {
                    o.insert("language");
                }
                _ => {}
            }
            varies(x, o);
            v.iter().for_each(|x| varies(x, o))
        }
        Expr::Not(a) | Expr::As(a, _) => varies(a, o),
        Expr::Bin(_, a, b) => {
            varies(a, o);
            varies(b, o)
        }
        Expr::Cond(a, b, c) => {
            varies(a, o);
            varies(b, o);
            varies(c, o)
        }
        Expr::Concat(v) => v.iter().for_each(|x| varies(x, o)),
        _ => {}
    }
}
fn posts(ns: &[Node], row: &str) -> bool {
    ns.iter().any(|n| {
        let Node::El(e) = n else { return false };
        e.get("if").is_none()
            && ((e.text("bind").is_some_and(|b| b.starts_with(row))
                && e.get("disabled").is_none()
                && !matches!(e.text("type"), Some("checkbox" | "radio")))
                || posts(&e.kids, row))
    })
}
/// Which parts the author wrote, looking through components of their own.
fn present(ns: &[Node], root: &str, set: &Set, out: &mut Vec<String>, depth: usize) {
    for n in ns {
        let Node::El(e) = n else { continue };
        if let Some(p) = e.tag.strip_prefix(root).and_then(|r| r.strip_prefix('.')) {
            out.push(p.into())
        }
        present(&e.kids, root, set, out, depth);
        if depth < 8
            && e.tag.starts_with(|c: char| c.is_uppercase())
            && let Some(d) = set.defs.get(&e.tag)
            && d.root() != root
        {
            present(&d.kids, root, set, out, depth + 1)
        }
    }
}
fn named(t: &Tag) -> bool {
    fn any(k: &Ir) -> bool {
        match k {
            Ir::Text(s) => !s.trim().is_empty(),
            Ir::Print(_) | Ir::Drawn(_) => true,
            Ir::Group(_, _, k) => k.iter().any(any),
            Ir::El(t) => named(t),
            Ir::Raw(_) | Ir::Attr(..) => false,
        }
    }
    t.live_text.is_some()
        || t.plain.iter().any(|a| a.0 == "aria-label")
        || t.attrs.iter().any(|a| a.0 == "aria-label")
        || t.kids.iter().any(any)
}

/// A page in two formats has to look at the same states in both.
pub fn agree(html: &Plan, text: &Plan) -> Vec<Fault> {
    let one = |a: &Plan, b: &Plan| {
        a.asks
            .difference(&b.asks)
            .map(|(p, v)| {
                Fault::new(
                    &b.file,
                    Pos::START,
                    "format",
                    format!("{} has a case for `{p}` being `{v}`, and this has none", a.file),
                    Some("say it here too, or handle it in neither".into()),
                )
            })
            .collect::<Vec<_>>()
    };
    let mut out = one(html, text);
    out.extend(one(text, html));
    out
}

pub fn styles(set: &Set, plans: &[Plan]) -> Vec<Fault> {
    fn named(nodes: &[Node], k: &str) -> bool {
        nodes
            .iter()
            .any(|n| matches!(n, Node::El(e) if e.text("class").is_some_and(|c| c.split_whitespace().any(|c| c == k)) || named(&e.kids, k)))
    }
    let mut bad = vec![];
    let used: BTreeSet<&String> = plans.iter().flat_map(|p| &p.comps).collect();
    for (c, s) in set.css.sheets.iter().filter(|(c, _)| used.contains(c)) {
        for (k, pos) in s.classes.iter().map(|(k, c)| (k, &c.pos)) {
            if !plans.iter().any(|p| p.classes.iter().any(|x| x.0 == *c && x.1 == *k))
                && !set.defs.values().any(|d| d.stem == *c && named(&d.kids, k))
            {
                bad.push(Fault::new(&s.file, *pos, "style", format!("no view uses `.{k}`"), Some("delete the rule".into())))
            }
        }
        for (a, v, pos) in &s.states {
            let vs: BTreeSet<String> =
                plans.iter().flat_map(|p| &p.states).filter(|x| x.0 == *c && x.1 == *a).flat_map(|x| x.2.clone()).collect();
            if !vs.is_empty()
                && !vs.contains("*")
                && !vs.contains(v)
                && !set
                    .defs
                    .values()
                    .any(|d| d.stem == *c && d.params.iter().any(|p| matches!(&p.takes, Takes::Values(l) if l.contains(v))))
            {
                bad.push(Fault::new(
                    &s.file,
                    *pos,
                    "style",
                    format!("`{a}` is never `{v}`"),
                    hint(v, &vs)
                        .or(Some(format!("it is one of {}", vs.iter().filter(|v| !v.is_empty()).cloned().collect::<Vec<_>>().join(", ")))),
                ))
            }
        }
    }
    bad
}

fn join(ir: Vec<Ir>) -> Vec<Ir> {
    let mut out = vec![];
    ir.into_iter().for_each(|n| one(n, &mut out));
    out
}
fn raw(s: &str, out: &mut Vec<Ir>) {
    if let Some(Ir::Raw(l)) = out.last_mut() { l.push_str(s) } else { out.push(Ir::Raw(s.into())) }
}
fn one(n: Ir, out: &mut Vec<Ir>) {
    match n {
        Ir::Text(t) => {
            let mut s = String::new();
            esc(&t, &mut s);
            raw(&s, out)
        }
        Ir::Group(None, None, k) => k.into_iter().for_each(|n| one(n, out)),
        Ir::Group(w, e, k) => out.push(Ir::Group(w, e, join(k))),
        Ir::El(t) if t.root.is_some() => out.push(Ir::El(t)),
        Ir::El(mut t)
            if t.bind.is_some()
                || !t.parts.is_empty()
                || t.live_text.is_some()
                || t.when.as_ref().is_some_and(|w| w.1.is_some())
                || t.each.as_ref().is_some_and(|e| e.2.is_some()) =>
        {
            t.kids = join(std::mem::take(&mut t.kids));
            out.push(Ir::El(t))
        }
        Ir::El(t) => {
            let t = *t;
            let mut made = vec![];
            let mut open = format!("<{}", t.tag);
            if !t.islands.is_empty() {
                attr("data-island", &t.islands.join(" "), &mut open)
            }
            if t.idle {
                attr("data-load", "idle", &mut open)
            }
            for (n, x) in &t.plain {
                attr(n, x.as_deref().unwrap_or(""), &mut open)
            }
            raw(&open, &mut made);
            for (n, e, _) in t.attrs {
                made.push(Ir::Attr(n, e))
            }
            raw(">", &mut made);
            if !VOID.contains(&t.tag.as_str()) {
                t.kids.into_iter().for_each(|n| one(n, &mut made));
                raw(&format!("</{}>", t.tag), &mut made)
            }
            if t.when.is_none() && t.each.is_none() {
                for n in made {
                    if let Ir::Raw(s) = &n { raw(s, out) } else { out.push(n) }
                }
            } else {
                out.push(Ir::Group(t.when.map(|w| w.0), t.each.map(|e| (e.0, e.1)), made))
            }
        }
        n => out.push(n),
    }
}
