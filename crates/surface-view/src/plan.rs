mod agree;
mod element;
mod expand;
mod join;
mod sent;

pub use agree::{agree, styles};

use crate::{
    Fault, Files, Pos, Ty,
    expr::{self, Env, Expr, Form, R, fold, on_the_server, subst},
    hint,
    html::{self, At, El, Node},
    ir::{Ir, Part, Plan},
    parts::{self, Def},
    reader::Look,
};
use join::join;
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

pub struct Set {
    pub css: crate::css::Styles,
    views: HashMap<String, (String, Rc<Vec<Node>>)>,
    texts: HashMap<String, (String, Rc<Vec<Node>>)>,
    pub defs: BTreeMap<String, Rc<Def>>,
    own: HashMap<String, Vec<String>>,
    islands: HashMap<String, Script>,
    sprites: BTreeMap<String, Vec<String>>,
    pub assets: BTreeMap<String, String>,
    modules: Vec<String>,
}

struct Script {
    acts: Option<Vec<String>>,
    parts: Vec<String>,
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

const MOST_WORK: usize = 200_000;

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

type Picked = (Expr, bool);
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
    transitions: Vec<(String, bool, String, Pos)>,
    own: Vec<String>,
    labels: usize,
    labelled: Vec<Expr>,
    unlabelled: Vec<(Option<Expr>, Fault)>,
    paragraph: bool,
    inside: Vec<String>,
    braces: Vec<Pos>,
    work: usize,
    ids: usize,
    fresh: usize,
    depth: usize,
    used: Vec<(String, Pos)>,
}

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
            let after = |mark: &str| -> Vec<String> {
                let id = |s: &str| s.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap().to_string();
                t.split(mark).skip(1).map(id).collect()
            };
            if files.island(n) {
                islands.insert(k.to_string(), Script { acts: crate::acts::of(&t), parts: after("parts.") });
            } else {
                own.insert(k.to_string(), after("export const "));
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
            .map(|n| (n.clone(), crate::files::symbols(&files.text(n)).map(|s| s.0.to_string()).collect()))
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
            transitions: vec![],
            labels: 0,
            labelled: vec![],
            unlabelled: vec![],
            paragraph: false,
            inside: vec![],
            braces: vec![],
            work: 0,
            ids: 0,
            fresh: 0,
            depth: 0,
            used: vec![],
        };
        let mut env = Env { names: shape.fields.iter().map(|(n, t)| (n.clone(), t.clone(), false)).collect() };
        c.p.ir = c.nodes(nodes, &mut env, &Args::default(), None);
        c.finish()
    }
}

pub(crate) fn close_brace(s: &str) -> Option<usize> {
    let mut quoted = false;
    for (i, c) in s.char_indices().skip(1) {
        if c == '\'' {
            quoted = !quoted;
        } else if c == '}' && !quoted {
            return Some(i);
        }
    }
    None
}

impl Comp<'_> {
    fn finish(mut self) -> Result<Plan, Vec<Fault>> {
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
        for (id, fault) in std::mem::take(&mut self.unlabelled) {
            if id.is_none_or(|id| !self.labelled.contains(&id)) {
                self.faults.push(fault)
            }
        }
        for (i, (n, row, f, pos)) in self.transitions.iter().enumerate() {
            if *row || self.transitions[..i].iter().any(|x| x.0 == *n) {
                self.faults.push(Fault::new(
                    f,
                    *pos,
                    "motion",
                    format!("two elements on this page would be named `{n}` in a transition, so the browser would skip it"),
                    Some("give the name to one of them".into()),
                ))
            }
        }
        self.sends();
        if !self.p.markdown {
            self.p.ir = join(std::mem::take(&mut self.p.ir))
        }
        if self.faults.is_empty() { Ok(self.p) } else { Err(self.faults) }
    }

    fn fault(&mut self, pos: Pos, code: &'static str, (text, help): (String, Option<String>)) {
        self.faults.push(Fault { file: self.file.clone(), pos, text, help, code })
    }
    fn blame(&mut self, pos: Pos, code: &'static str, what: (String, Option<String>)) {
        let (file, pos) = self.used.last().cloned().unwrap_or((self.file.clone(), pos));
        self.in_file(&file, |c| c.fault(pos, code, what))
    }
    fn in_file<T>(&mut self, file: &str, f: impl FnOnce(&mut Self) -> T) -> T {
        let was = std::mem::replace(&mut self.file, file.into());
        let out = f(self);
        self.file = was;
        out
    }
    fn where_used(&self, pos: Pos, code: &'static str, what: (String, Option<String>)) -> Fault {
        let page = self.p.file.clone();
        let own = if self.file == page { None } else { self.used.iter().rposition(|u| u.0 == page) };
        let (file, pos) = own.map_or((self.file.clone(), pos), |i| self.used[i].clone());
        let inside =
            own.and_then(|i| self.used.get(i + 1)).map(|(f, p)| format!(". It is at {f}:{}:{}", p.line, p.col)).unwrap_or_default();
        Fault { file, pos, text: what.0, help: what.1.map(|h| h + &inside), code }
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
        self.in_file(&s.file, |c| f(c, &s.args))
    }

    fn class(&mut self, list: &str, pos: Pos, own: bool) -> Option<String> {
        let comp = self.stem();
        match self.set.css.resolve(&comp, list, own) {
            Ok((l, used, utils)) => {
                for c in used {
                    if let Some(d) = self.set.css.sheets[&comp].classes[&c].base.iter().find(|d| d.name == "view-transition-name") {
                        let n = d.css.split(':').nth(1).unwrap_or("").trim().trim_end_matches(';').to_string();
                        if n != "none" && n != "match-element" {
                            self.transitions.push((n, !self.rows.is_empty(), self.file.clone(), pos))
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

    fn sub(&mut self, e: Expr, a: &Args, pos: Pos) -> Option<Expr> {
        let Some(map) = &a.map else { return Some(e) };
        let mut bad: Option<(String, Option<String>)> = None;
        let (room, mut size) = (MOST_WORK.saturating_sub(self.work), 0);
        let out = subst(&e, &mut |p| {
            if size > room {
                return None;
            }
            if let Some(x) = map.get(&p[0]) {
                size += x.size();
                if size > room {
                    return None;
                }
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
                    Some(Some(s)) => s.map.get(p.get(1)?).cloned().inspect(|x| size += x.size()).or_else(|| {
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
        self.spend(pos, size)?;
        Some(out)
    }

    fn asks(&mut self, e: &Expr) {
        e.walk(&mut |e| {
            let Expr::Bin(crate::expr::BinOp::Eq | crate::expr::BinOp::Ne, a, b) = e else { return };
            for (a, b) in [(a, b), (b, a)] {
                if let (Expr::Path(p), Expr::Str(s)) = (strip(a), strip(b)) {
                    let head = self.rows.iter().rev().find(|r| r.0 == p[0]).map_or(p[0].clone(), |r| pattern(&r.1));
                    self.p.asks.insert((std::iter::once(head).chain(p[1..].iter().cloned()).collect::<Vec<_>>().join("."), s.clone()));
                }
            }
        })
    }
    fn spend(&mut self, pos: Pos, n: usize) -> Option<()> {
        let within = self.work <= MOST_WORK;
        self.work += n;
        if within && self.work > MOST_WORK {
            self.fault(
                pos,
                "component",
                ("this view is worked out from too many pieces".into(), Some("use fewer components inside one another".into())),
            )
        }
        (self.work <= MOST_WORK).then_some(())
    }
    fn typed(&mut self, e: Expr, pos: Pos, env: &Env) -> Option<(Expr, Ty, bool)> {
        let t = self.try_(pos, env.ty(&e))?;
        self.asks(&e);
        let e = fold(e);
        let l = self.try_(pos, env.live(&e))?;
        e.walk(&mut |e| {
            let look = match e {
                Expr::Show(_, Form::Moment(look)) => Some(*look),
                Expr::Show(_, Form::Number | Form::Money) => None,
                Expr::Call(_, m, _) if m == "count" => None,
                Expr::Call(_, m, _) if let Some(look) = Look::named(m) => Some(look),
                _ => return,
            };
            self.p.reads.extend(match look {
                Some(Look::Iso) => &[][..],
                Some(Look::Ago) => &["now"],
                Some(_) => &["zone", "language"],
                None => &["language"],
            })
        });
        Some((e, t, l))
    }
    fn parse(&mut self, s: &str, pos: Pos, env: &Env, a: &Args) -> Option<(Expr, Ty, bool)> {
        let e = self.try_(pos, expr::parse(s))?;
        let e = self.sub(e, a, pos)?;
        self.typed(e, pos, env)
    }

    fn value(&mut self, s: &str, pos: Pos, env: &Env, a: &Args, mode: Mode) -> Option<(Expr, Ty, bool)> {
        let mut braces = std::mem::take(&mut self.braces).into_iter();
        let (mut segs, mut at) = (vec![], vec![]);
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let pos = braces.next().unwrap_or(pos);
            if i > 0 {
                segs.push(Expr::Str(rest[..i].into()))
            }
            let Some(j) = close_brace(&rest[i..]) else {
                self.fault(pos, "expression", ("`{` is never closed".into(), None));
                return None;
            };
            let e = self.try_(pos, expr::parse(&rest[i + 1..i + j]))?;
            segs.push(self.sub(e, a, pos)?);
            at.resize(segs.len(), pos);
            rest = &rest[i + j + 1..];
        }
        if !rest.is_empty() {
            segs.push(Expr::Str(rest.into()))
        }
        if segs.len() > 1 || mode != Mode::Keep {
            at.resize(segs.len(), pos);
            for (x, pos) in segs.iter_mut().zip(at) {
                self.shown(x, pos, env, mode)?
            }
        }
        let e = if segs.len() == 1 { segs.pop().unwrap() } else { Expr::Concat(segs) };
        self.typed(e, pos, env)
    }

    fn shown(&mut self, x: &mut Expr, pos: Pos, env: &Env, mode: Mode) -> Option<()> {
        if let Expr::Concat(v) = x {
            return v.iter_mut().try_for_each(|x| self.shown(x, pos, env, mode));
        }
        let (t, live) = (self.try_(pos, env.ty(x))?, self.try_(pos, env.live(x))?);
        let form = match t {
            Ty::Moment | Ty::Money if live => {
                self.fault(pos, "reader", on_the_server(&t));
                return None;
            }
            Ty::Moment => Form::Moment(if mode == Mode::Machine { Look::Iso } else { Look::Usual }),
            Ty::Money => Form::Money,
            Ty::Int if mode == Mode::Reader && !live && !matches!(x, Expr::Int(_)) => Form::Number,
            _ => return Some(()),
        };
        *x = Expr::Show(x.clone().into(), form);
        Some(())
    }

    fn nodes(&mut self, ns: &[Node], env: &mut Env, a: &Args, pick: Option<&Picked>) -> Vec<Ir> {
        let mut out = vec![];
        for n in ns {
            let (Node::Text(_, pos, _) | Node::El(El { pos, .. })) = n;
            if self.spend(*pos, 1).is_none() {
                break;
            }
            match n {
                Node::Text(t, pos, braces) => {
                    if !t.contains('{') {
                        out.push(Ir::Text(t.clone()));
                        continue;
                    }
                    self.braces.clone_from(braces);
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

    fn el(&mut self, e: &El, env: &mut Env, a: &Args, pick: Option<&Picked>, out: &mut Vec<Ir>) {
        let set = self.set;
        if e.tag == "children" {
            let Some(up) = &a.up else {
                return self.fault(e.pos, "component", ("<children> has a meaning only inside a part".into(), None));
            };
            if a.kids.is_empty() {
                return out.extend(self.nodes(&e.kids, env, a, pick));
            }
            return out.extend(self.in_file(&up.file, |c| c.nodes(&a.kids, env, &up.args, pick)));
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
        let mut live_prev: Vec<(usize, bool)> = vec![];
        let scope_at = self.scope.len();
        if def.is_none()
            && let Some(at) = e.get("live")
        {
            self.needs("live", at.pos, "a live view");
            let names: Vec<String> =
                at.val.clone().unwrap_or_default().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            for n in &names {
                match env.names.iter_mut().enumerate().rev().find(|(_, x)| x.0 == *n) {
                    Some((idx, x)) => {
                        live_prev.push((idx, x.2));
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
        if !live_prev.is_empty() {
            for (idx, was) in live_prev.into_iter().rev() {
                env.names[idx].2 = was;
            }
            self.scope.truncate(scope_at);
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
}

fn strip(e: &Expr) -> &Expr {
    match e {
        Expr::As(x, _) => strip(x),
        x => x,
    }
}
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
