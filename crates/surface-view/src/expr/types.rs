use super::{
    Expr,
    syntax::{R, err},
};
use crate::{Ty, hint, near, reader::Look};

const TEXT_LENGTH: &str = "text has no len() in a view, because Rust counts bytes and the browser counts UTF-16 units";
const METHODS: &str = "a list has len(), is_empty() and contains(x); text has is_empty() and trim(); a number has count('one', 'many'); \
    a moment has usual(), ago(), date(), time(), day() and short(); money has above(x); what is wrong with a form has at(field)";

pub(crate) fn on_the_server(t: &Ty) -> (String, Option<String>) {
    (
        format!("{} is written for the reader on the server, so a live view cannot print it", t.name()),
        Some("keep it out of the `live` list".into()),
    )
}
fn one_of<'n>(want: &str, have: impl Iterator<Item = &'n String> + Clone, all: &str) -> Option<String> {
    hint(want, have.clone()).or_else(|| Some(format!("{all} {}", have.cloned().collect::<Vec<_>>().join(", "))))
}

pub fn roots(e: &Expr, o: &mut Vec<String>) {
    e.walk(&mut |e| {
        if let Expr::Path(p) = e {
            o.push(p[0].clone())
        }
    })
}

pub struct Env {
    pub names: Vec<(String, Ty, bool)>,
}
impl Env {
    pub fn get(&self, n: &str) -> R<&(String, Ty, bool)> {
        self.names
            .iter()
            .rev()
            .find(|x| x.0 == n)
            .ok_or_else(|| (format!("`{n}` is not a field of this component"), hint(n, self.names.iter().map(|x| &x.0))))
    }
    pub fn live(&self, e: &Expr) -> R<bool> {
        let mut names = vec![];
        roots(e, &mut names);
        let all = names.iter().map(|n| self.get(n)).collect::<R<Vec<_>>>()?;
        match (all.iter().find(|x| x.2), all.iter().find(|x| !x.2)) {
            (Some(a), Some(b)) => Err((
                format!("`{}` changes in the browser and `{}` stays on the server", a.0, b.0),
                Some(format!("list `{}` in the `live` attribute, or split the expression", b.0)),
            )),
            (a, _) => Ok(a.is_some()),
        }
    }
    pub fn ty(&self, e: &Expr) -> R<Ty> {
        Ok(match e {
            Expr::Str(_) | Expr::Show(..) => Ty::Str,
            Expr::Int(_) => Ty::Int,
            Expr::Bool(_) => Ty::Bool,
            Expr::As(_, t) => t.clone(),
            Expr::Path(p) => self.field(p)?,
            Expr::Concat(v) => {
                for x in v {
                    let t = self.ty(x)?;
                    if !t.prints() {
                        return err(format!("{} does not print as text", t.name()));
                    }
                }
                Ty::Str
            }
            Expr::Not(x) => self.all(&[x], &Ty::Bool, Ty::Bool)?,
            Expr::Cond(c, a, b) => {
                self.want(c, &Ty::Bool)?;
                let (t, u) = (self.ty(a)?, self.ty(b)?);
                if t != u {
                    return err(format!("the two results are {} and {}", t.name(), u.name()));
                }
                t
            }
            Expr::Bin(o, a, b) => self.joined(o, a, b)?,
            Expr::Call(x, m, a) => self.called(x, m, a)?,
        })
    }
    fn field(&self, p: &[String]) -> R<Ty> {
        let mut t = &self.get(&p[0])?.1;
        for f in &p[1..] {
            let Ty::Struct(s) = t else { return err(format!("{} has no field `{f}`", t.name())) };
            t =
                s.fields.iter().find(|x| x.0 == *f).map(|x| &x.1).ok_or_else(|| {
                    (format!("{} has no field `{f}`", s.name), one_of(f, s.fields.iter().map(|x| &x.0), "its fields are"))
                })?;
        }
        Ok(t.clone())
    }
    fn joined(&self, o: &str, a: &Expr, b: &Expr) -> R<Ty> {
        match (o, self.ty(a)?) {
            ("&&" | "||", _) => self.all(&[a, b], &Ty::Bool, Ty::Bool),
            ("+", Ty::Str) => self.all(&[b], &Ty::Str, Ty::Str),
            ("+" | "-", _) => self.all(&[a, b], &Ty::Int, Ty::Int),
            ("==" | "!=", t @ (Ty::List(_) | Ty::Struct(_))) => err(format!("{} cannot be compared", t.name())),
            ("==" | "!=", t) => self.all(&[b], &t, Ty::Bool),
            (_, Ty::Moment) => self.all(&[b], &Ty::Moment, Ty::Bool),
            (_, Ty::Money) => Err((
                "money has no order until both sides share a currency".into(),
                Some("use a.above(b), which is false when the currencies differ".into()),
            )),
            _ => self.all(&[a, b], &Ty::Int, Ty::Bool),
        }
    }
    fn called(&self, x: &Expr, m: &str, a: &[Expr]) -> R<Ty> {
        match (self.ty(x)?, m, a) {
            (Ty::List(_), "len", []) => Ok(Ty::Int),
            (Ty::List(_) | Ty::Str | Ty::View | Ty::Wrong, "is_empty", []) => Ok(Ty::Bool),
            (Ty::Str, "trim", []) => Ok(Ty::Str),
            (t @ Ty::Moment, m, []) if Look::named(m).is_some() => {
                if self.live(x)? {
                    Err(on_the_server(&t))
                } else {
                    Ok(Ty::Str)
                }
            }
            (Ty::Wrong, "at", [f]) => self.all(&[f], &Ty::Str, Ty::Str),
            (Ty::Int, "count", [one, many]) => self.all(&[one, many], &Ty::Str, Ty::Str),
            (Ty::List(t), "contains", [x]) => self.all(&[x], &t, Ty::Bool),
            (Ty::Money, "above", [x]) => self.all(&[x], &Ty::Money, Ty::Bool),
            (Ty::Str, "len", []) => Err((TEXT_LENGTH.into(), Some("use is_empty(), or compute it in the handler".into()))),
            (t, m, _) => Err((format!("{} has no `{m}` in a view", t.name()), Some(METHODS.into()))),
        }
    }
    fn all(&self, these: &[&Expr], are: &Ty, so: Ty) -> R<Ty> {
        these.iter().try_for_each(|e| self.want(e, are)).map(|()| so)
    }
    pub fn want(&self, e: &Expr, t: &Ty) -> R<()> {
        if let (Expr::Str(s), Ty::Enum(n, vs)) = (e, t) {
            return if vs.contains(s) {
                Ok(())
            } else {
                let help = near(s, vs).map(|h| format!("did you mean '{h}'?"));
                Err((format!("`{s}` is not a {n}"), help.or_else(|| Some(format!("it is one of {}", vs.join(", "))))))
            };
        }
        if let (Expr::Cond(c, a, b), Ty::Enum(..)) = (e, t) {
            self.want(c, &Ty::Bool)?;
            self.want(a, t)?;
            return self.want(b, t);
        }
        let g = self.ty(e)?;
        if g == *t { Ok(()) } else { err(format!("this is {} where {} is needed", g.name(), t.name())) }
    }
}
