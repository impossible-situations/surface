use super::{Args, Around, Comp, Mode, Picked, Scope, Set, Shared, strip};
use crate::{
    Pos, Ty, elements,
    expr::{Env, Expr, fold},
    hint,
    html::{At, El, Node},
    ir::Ir,
    parts::{Def, Param, Takes},
};
use std::{collections::HashMap, rc::Rc};

const DEEP: usize = 24;

impl Comp<'_> {
    fn accepts<'a>(&'a self, d: &'a Def, n: &str) -> bool {
        fn check<'a>(set: &'a Set, d: &'a Def, n: &str, seen: &mut Vec<&'a str>) -> bool {
            if ["data-", "aria-", "on-"].iter().any(|p| n.starts_with(p)) {
                return d.tops().next().is_some();
            }
            if seen.len() > DEEP || seen.contains(&d.name.as_str()) {
                return false;
            }
            seen.push(&d.name);
            let ok = d.tops().any(|t| match set.defs.get(&t.tag).filter(|x| !(x.is_tag() && x.file == d.file)) {
                Some(x) => x.param(n).is_some() || check(set, x, n, seen),
                None => elements::known(&t.tag, n),
            });
            seen.pop();
            ok
        }
        check(self.set, d, n, &mut vec![])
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

    pub(super) fn expand(&mut self, d: Rc<Def>, e: &El, env: &mut Env, a: &Args, pick: Option<&Picked>, maybe: bool) -> Vec<Ir> {
        if self.depth > DEEP {
            self.fault(e.pos, "component", (format!("<{}> contains itself", d.name), None));
            return vec![];
        }
        self.p.comps.push(d.stem.clone());
        let Some(outer) = self.placed(&d, e, maybe) else { return vec![] };
        let here = Rc::new(Scope { args: a.clone(), file: self.file.clone() });
        let mut parts = vec![];
        if d.is_whole() {
            present(&e.kids, &d.name, self.set, &mut parts, 0)
        }
        let given = passed(e).map(|x| x.name.clone()).chain((!e.kids.is_empty()).then(|| "children".to_string())).collect();
        let mut b =
            Args { map: None, given: Rc::new(given), parts: Rc::new(parts), outer: Rc::new(outer), kids: e.kids.clone(), up: Some(here) };
        let Some((map, mut on)) = self.values(&d, e, env, a, &mut b) else { return vec![] };
        let bare = d.is_tag() && matches!(map.get("kind").map(strip), Some(Expr::Str(k)) if k == "bare");
        on.iter_mut().for_each(|at| at.outside |= !bare);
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
        let stands = d.is_part() && self.outside(d.root()).is_none();
        if stands {
            self.alone.push(d.root().into())
        }
        if d.is_whole() {
            let shared = Rc::new(Shared { map: map.clone(), parts: b.parts.to_vec() });
            self.around.push(Around { name: d.name.clone(), shared, seen: vec![] })
        }
        b.map = Some(Rc::new(map));
        self.depth += 1;
        self.used.push((self.file.clone(), e.pos));
        let made = self.in_file(&d.file, |c| c.nodes(&kids, env, &b, pick));
        self.used.pop();
        self.depth -= 1;
        if stands {
            self.alone.pop();
        }
        if d.is_whole() {
            let seen = self.around.pop().unwrap().seen;
            for p in self.set.defs.values().filter(|p| p.required && p.root() == d.name && p.name != d.name) {
                if !seen.iter().any(|s| s.0 == p.name) {
                    let about = (!p.about.is_empty()).then(|| p.about.clone());
                    self.fault(e.pos, "component", (format!("<{}> needs a <{}>", d.name, p.name), about))
                }
            }
        }
        made
    }

    fn outside(&self, n: &str) -> Option<usize> {
        self.around.iter().rposition(|x| x.name == n)
    }
    fn placed(&mut self, d: &Def, e: &El, maybe: bool) -> Option<HashMap<String, Option<Rc<Shared>>>> {
        let mut outer: HashMap<_, _> =
            d.reads.iter().map(|n| (n.clone(), self.outside(n).map(|i| self.around[i].shared.clone()))).collect();
        if !d.is_part() {
            return Some(outer);
        }
        let root = d.root();
        if let Some(i) = self.outside(root) {
            if d.once && !maybe && self.around[i].seen.iter().any(|s| s.0 == d.name && !s.1) {
                self.fault(e.pos, "component", (format!("this <{root}> already has a <{}>", d.name), None))
            }
            self.around[i].seen.push((d.name.clone(), maybe));
            outer.insert(root.into(), Some(self.around[i].shared.clone()));
            return Some(outer);
        }
        let from_root = |p: &&Param| p.default.as_deref().is_some_and(|x| x.contains(&format!("{{{root}.")));
        let given = d.params.iter().filter(from_root).any(|p| e.get(&p.name).is_some());
        if given || d.reads.is_empty() && self.alone.iter().any(|r| r == root) {
            return Some(outer);
        }
        let by = d.params.iter().find(from_root).map(|p| format!(", or pass `{}`", p.name)).unwrap_or_default();
        self.fault(e.pos, "component", (format!("<{}> goes inside <{root}>", d.name), Some(format!("move it in{by}"))));
        None
    }
    fn values(&mut self, d: &Def, e: &El, env: &Env, a: &Args, b: &mut Args) -> Option<(HashMap<String, Expr>, Vec<At>)> {
        let mut map: HashMap<String, Expr> = HashMap::new();
        let (mut on, mut ok) = (vec![], true);
        for at in passed(e) {
            if let Some(p) = d.param(&at.name) {
                match self.within(at, a, |c, a| c.arg(d, p, at, env, a)) {
                    Some(x) => {
                        map.insert(p.name.clone(), x);
                    }
                    None => ok = false,
                }
            } else if self.accepts(d, &at.name) {
                on.push(At { from: at.from.clone().or(b.up.clone()), ..at.clone() })
            } else {
                let have: Vec<&str> = d.params.iter().map(|p| p.name.as_str()).collect();
                let help = hint(&at.name, &have).or((!have.is_empty()).then(|| format!("it takes {}", have.join(", "))));
                let what = (format!("<{}> has no parameter `{}`", d.name, at.name), help);
                self.within(at, a, |c, _| c.fault(at.pos, "component", what));
                ok = false;
            }
        }
        let unset: Vec<&Param> = d.params.iter().filter(|p| e.get(&p.name).is_none()).collect();
        for p in &unset {
            if p.default.is_none() && !p.auto {
                self.fault(e.pos, "component", (format!("<{}> needs `{}`", d.name, p.name), Some(format!("it takes {}", p.takes.name()))));
                ok = false
            }
        }
        for p in unset {
            let Some(default) = p.default.as_deref().filter(|_| !p.auto) else {
                if p.auto {
                    let id = self.in_file(&d.file, |c| c.id(e.pos));
                    map.insert(p.name.clone(), id);
                }
                continue;
            };
            let x = if default.contains('{') {
                self.worked_out(default, p.pos, d, env, &mut map, b).map(|x| x.0)
            } else {
                Some(match &p.takes {
                    Takes::Bool => Expr::Bool(default == "true"),
                    Takes::Number => Expr::Int(default.parse().unwrap_or(0)),
                    Takes::Values(vs) => Expr::As(Expr::Str(default.into()).into(), Ty::Enum(p.name.clone(), vs.clone())),
                    _ => Expr::Str(default.into()),
                })
            };
            ok &= x.is_some();
            map.extend(x.map(|x| (p.name.clone(), x)));
        }
        for (n, v, pos) in &d.lets {
            let x = self.worked_out(v, *pos, d, env, &mut map, b);
            ok &= x.is_some();
            map.extend(x.map(|(x, t)| {
                let x = if matches!(t, Ty::Enum(..)) { Expr::As(x.into(), t) } else { x };
                (n.clone(), x)
            }));
        }
        ok.then_some((map, on))
    }
    fn worked_out(&mut self, v: &str, pos: Pos, d: &Def, env: &Env, map: &mut HashMap<String, Expr>, b: &mut Args) -> Option<(Expr, Ty)> {
        b.map = Some(Rc::new(std::mem::take(map)));
        let made = self.in_file(&d.file, |c| c.value(v, pos, env, b, Mode::Keep)).map(|x| (x.0, x.1));
        *map = b.map.take().map(Rc::unwrap_or_clone).unwrap_or_default();
        made
    }
}

fn passed(e: &El) -> impl Iterator<Item = &At> {
    e.attrs.iter().filter(|x| x.name != "if" && x.name != "each")
}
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
