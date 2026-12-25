use super::{Args, Comp, Island, Mode, Picked, pattern};
use crate::{
    Fault, Pos, Ty, elements,
    expr::{self, Act, Env, Expr, Form, fold, parse_act},
    hint,
    html::{At, El, Node},
    ir::{Ir, Kind, Part, Tag},
};

impl Comp<'_> {
    pub(super) fn raw(&mut self, e: &El, env: &mut Env, a: &Args, pick: Option<&Picked>, root: Option<Vec<String>>) -> Ir {
        let set = self.set;
        if !elements::TAGS.contains(&e.tag.as_str()) && !e.tag.contains('-') {
            self.fault(e.pos, "markup", (format!("<{}> is not an element", e.tag), hint(&e.tag, elements::TAGS)))
        }
        if self.paragraph && elements::ENDS_A_PARAGRAPH.contains(&e.tag.as_str()) {
            let what = (format!("a browser ends the <p> where this <{}> starts", e.tag), Some("use a <div> in place of the <p>".into()));
            self.faults.push(self.where_used(e.pos, "markup", what))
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
            let known = island && elements::known("div", &at.name) || elements::known(&e.tag, &at.name);
            let held = at.name != "class" && (t.plain.iter().any(|x| x.0 == at.name) || t.attrs.iter().any(|x| x.0 == at.name));
            let text = at.val.clone();
            let outer = a;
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
                        (format!("<{}> has no attribute `{}`", e.tag, at.name), hint(&at.name, elements::takes(&e.tag))),
                    );
                }
                if at.name == "bind" {
                    let kind = e
                        .get("type")
                        .and_then(|x| x.val.clone())
                        .map(|v| {
                            if v.contains('{') {
                                c.within(e.get("type").unwrap(), outer, |c, a| c.value(&v, at.pos, env, a, Mode::Machine))
                                    .map(|x| pattern(&x.0))
                                    .unwrap_or_default()
                            } else {
                                v
                            }
                        })
                        .unwrap_or_default();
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
        let outer = match e.tag.as_str() {
            tag @ ("a" | "button") => self.inside.iter().rev().find(|t| *t == "a" || *t == "button").map(|o| (tag, o.clone())),
            tag => self.inside.iter().find(|o| *o == "form" && tag == "form").map(|o| (tag, o.clone())),
        };
        if let Some((tag, outer)) = outer {
            self.fault(e.pos, "markup", (format!("a <{tag}> cannot be inside a <{outer}>, so a browser ends the first there"), None))
        }
        self.inside.push(e.tag.clone());
        self.labels += (e.tag == "label") as usize;
        self.in_file(&kf, |c| c.filled(&kids, env, &ka, inner.as_ref().or(pick), &mut t));
        self.inside.pop();
        if island && let Some(i) = self.islands.pop_if(|i| i.name == e.tag) {
            if let Some(m) = set.islands[&i.name].parts.iter().find(|p| !i.have.contains(p)) {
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
            let what = ("this button has no name".into(), Some("give it text or an aria-label".into()));
            self.faults.push(self.where_used(e.pos, "a11y", what))
        }
        let has = |n: &str| t.plain.iter().any(|x| x.0 == n) || t.attrs.iter().any(|x| x.0 == n);
        let holds = |n: &str| {
            let plain = t.plain.iter().find(|x| x.0 == n).map(|x| Expr::Str(x.1.clone().unwrap_or_default()));
            plain.or_else(|| t.attrs.iter().find(|x| x.0 == n).map(|x| x.1.clone()))
        };
        let quiet = |n: &str| t.plain.iter().any(|x| x.0 == "type" && x.1.as_deref() == Some(n));
        if matches!(e.tag.as_str(), "input" | "select" | "textarea")
            && !quiet("hidden")
            && !has("aria-label")
            && !has("aria-labelledby")
            && self.labels == 0
        {
            let what = (
                format!("this <{}> has no name", e.tag),
                Some("put it in a <label>, name its id in a label's `for`, or give it an aria-label".into()),
            );
            self.unlabelled.push((holds("id"), self.where_used(e.pos, "a11y", what)))
        }
        if e.tag == "label" {
            self.labelled.extend(holds("for"))
        }
        self.labels -= (e.tag == "label") as usize;
        if e.tag == "option"
            && let Some((x, _)) = pick
        {
            if !has("value") {
                self.fault(e.pos, "bind", ("this <option> has no value for its <select> to hold".into(), Some("add value=\"…\"".into())))
            }
            t.bind = Some((x.clone(), Kind::Pick, false))
        }
        Ir::El(Box::new(t))
    }

    fn filled(&mut self, kids: &[Node], env: &mut Env, a: &Args, pick: Option<&Picked>, t: &mut Tag) {
        if let [Node::Text(s, pos, braces)] = kids
            && s.contains('{')
        {
            self.braces.clone_from(braces);
            if let Some((x, ty, live)) = self.value(s, *pos, env, a, Mode::Reader) {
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
            self.paragraph = t.tag == "p" || outside && !["button", "td", "th", "caption"].contains(&t.tag.as_str());
            t.kids = self.nodes(kids, env, a, pick);
            self.paragraph = outside
        }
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
            ("input", k, Ty::Str) if !matches!(k, "checkbox" | "radio") => Kind::Text,
            ("textarea", _, Ty::Str) => Kind::Text,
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
        let base = if path.len() > 1 { path[1..].join(".") } else { path[0].clone() };
        segs.insert(0, Expr::Str(base));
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
                match self.islands.last().map(|i| (i.name.clone(), &set.islands[&i.name].acts)) {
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
                let Some(act) = self.try_(pos, parse_act(v.unwrap_or(""))) else { return };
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
                let mut blank = None;
                if let Act::Push(l) | Act::Remove(l, _) | Act::Move(l, ..) = &act {
                    self.moved.push((l.clone(), self.file.clone(), pos))
                }
                let live_target = |e: &Expr| -> expr::R<()> {
                    if !matches!(e, Expr::Path(_)) {
                        return Err(("a live action can change only a field".into(), None));
                    }
                    if !env.live(e)? {
                        let Expr::Path(p) = e else { unreachable!() };
                        return Err((
                            format!("`{}` stays on the server, so a live action cannot change it", p[0]),
                            Some(format!("list `{}` in the `live` attribute", p[0])),
                        ));
                    }
                    Ok(())
                };
                let live_expr = |e: &Expr| -> expr::R<()> {
                    for n in e.roots() {
                        if !env.get(n)?.2 {
                            return Err((
                                format!("`{n}` stays on the server, so a live action cannot read it"),
                                Some(format!("list `{n}` in the `live` attribute")),
                            ));
                        }
                    }
                    Ok(())
                };
                let ok = match &act {
                    Act::Set(l, r) => live_target(l).and_then(|()| live_expr(r)).and_then(|()| env.ty(l)).and_then(|t| env.want(r, &t)),
                    Act::Push(l) => live_target(l).and_then(|()| env.ty(l)).and_then(|t| match t {
                        Ty::List(t) => {
                            blank = Some(t.blank());
                            Ok(())
                        }
                        t => Err((format!("{} is not a list", t.name()), None)),
                    }),
                    Act::Remove(l, i) | Act::Move(l, i, _) => {
                        live_target(l).and_then(|()| live_expr(i)).and_then(|()| env.ty(l)).and_then(|t| match t {
                            Ty::List(t) => env.want(i, &t),
                            t => Err((format!("{} is not a list", t.name()), None)),
                        })
                    }
                    Act::Own(f, v) => {
                        if self.own.contains(f) {
                            self.p.own.push(f.clone());
                            v.iter().try_for_each(|x| live_expr(x).and_then(|()| env.ty(x).map(|_| ())))
                        } else {
                            Err((
                                format!("this component's .ts exports no `{f}`"),
                                hint(f, &self.own).or(Some(format!("add `export const {f} = (draft) => …` beside the view"))),
                            ))
                        }
                    }
                };
                if self.try_(pos, ok).is_some() {
                    let id = self.part(Part::On(n[3..].into(), Box::new(act), blank));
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
        let link = elements::LINKS.contains(&n) || e.tag == "use" && n == "href";
        let mode = if elements::TOLD.contains(&n) { Mode::Reader } else { Mode::Machine };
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

fn near_act(f: &str, acts: &[String]) -> Option<String> {
    crate::near(f, acts).map(|h| format!("did you mean `{h}()`?")).or(Some(if acts.is_empty() {
        "its function returns no actions".into()
    } else {
        format!("it has {}", acts.join(", "))
    }))
}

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

fn names(tag: &str, n: &str) -> bool {
    matches!(n, "aria-label" | "aria-labelledby") || tag == "img" && n == "alt"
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
        || t.plain.iter().any(|a| names(&t.tag, &a.0) && a.1.as_deref().is_some_and(|v| !v.trim().is_empty()))
        || t.attrs.iter().any(|a| names(&t.tag, &a.0))
        || t.kids.iter().any(any)
}
