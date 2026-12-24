use super::{Act, BinOp, Expr};

const OPS: [&str; 18] = ["==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "?", ":", "+", "-", "(", ")", ".", ",", "="];

pub type R<T> = Result<T, (String, Option<String>)>;
pub(super) fn err<T>(t: impl Into<String>) -> R<T> {
    Err((t.into(), None))
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Id(String),
    Str(String),
    Int(i64),
    Op(&'static str),
}

const LONG: usize = 200;

fn lex(s: &str) -> R<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    'n: while i < c.len() {
        if out.len() == LONG {
            return err("the expression is too long: work it out in the handler");
        }
        let x = c[i];
        if x.is_whitespace() {
            i += 1;
            continue;
        }
        if x.is_alphabetic() || x == '_' {
            let a = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1
            }
            out.push(Tok::Id(c[a..i].iter().collect()));
            continue;
        }
        if x.is_ascii_digit() {
            let a = i;
            while i < c.len() && c[i].is_ascii_digit() {
                i += 1
            }
            let Ok(n) = c[a..i].iter().collect::<String>().parse() else { return err("the number is too large") };
            out.push(Tok::Int(n));
            continue;
        }
        if x == '\'' {
            let a = i + 1;
            i += 1;
            while i < c.len() && c[i] != '\'' {
                i += 1
            }
            if i == c.len() {
                return err("the text literal has no closing quote");
            }
            out.push(Tok::Str(c[a..i].iter().collect()));
            i += 1;
            continue;
        }
        for op in OPS {
            if op.chars().eq(c[i..].iter().take(op.len()).copied()) {
                out.push(Tok::Op(op));
                i += op.len();
                continue 'n;
            }
        }
        return err(format!("`{x}` has no meaning in a view expression"));
    }
    Ok(out)
}

struct P {
    t: Vec<Tok>,
    i: usize,
}
impl P {
    fn op(&mut self, o: &str) -> bool {
        if matches!(self.t.get(self.i), Some(Tok::Op(x)) if *x == o) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, o: &str) -> R<()> {
        if self.op(o) { Ok(()) } else { err(format!("expected `{o}`")) }
    }
    fn cond(&mut self) -> R<Expr> {
        let c = self.bin(0)?;
        if self.op("?") {
            let a = self.cond()?;
            self.need(":")?;
            let b = self.cond()?;
            return Ok(Expr::Cond(c.into(), a.into(), b.into()));
        }
        Ok(c)
    }
    fn bin(&mut self, lv: usize) -> R<Expr> {
        const L: [&[&str]; 4] = [&["||"], &["&&"], &["==", "!=", "<=", ">=", "<", ">"], &["+", "-"]];
        if lv == L.len() {
            return self.un();
        }
        let mut l = self.bin(lv + 1)?;
        while let Some(Tok::Op(o)) = self.t.get(self.i).cloned() {
            if !L[lv].contains(&o) {
                break;
            }
            self.i += 1;
            l = Expr::Bin(BinOp::from_token(o).expect("binary operator"), l.into(), self.bin(lv + 1)?.into());
        }
        Ok(l)
    }
    fn args(&mut self) -> R<Vec<Expr>> {
        let mut a = vec![];
        while !self.op(")") {
            a.push(self.cond()?);
            if !self.op(",") {
                self.need(")")?;
                break;
            }
        }
        Ok(a)
    }
    fn un(&mut self) -> R<Expr> {
        if self.op("!") {
            return Ok(Expr::Not(self.un()?.into()));
        }
        if let (Some(Tok::Op("-")), Some(Tok::Int(n))) = (self.t.get(self.i), self.t.get(self.i + 1)) {
            let e = Expr::Int(-n);
            self.i += 2;
            return Ok(e);
        }
        let mut e = match self.t.get(self.i).cloned() {
            Some(Tok::Str(s)) => {
                self.i += 1;
                Expr::Str(s)
            }
            Some(Tok::Int(n)) => {
                self.i += 1;
                Expr::Int(n)
            }
            Some(Tok::Op("(")) => {
                self.i += 1;
                let e = self.cond()?;
                self.need(")")?;
                e
            }
            Some(Tok::Id(s)) => {
                self.i += 1;
                match s.as_str() {
                    "true" => Expr::Bool(true),
                    "false" => Expr::Bool(false),
                    _ => Expr::Path(vec![s]),
                }
            }
            _ => return err("the expression ends where a value should be"),
        };
        while self.op(".") {
            let Some(Tok::Id(n)) = self.t.get(self.i).cloned() else { return err("expected a field after `.`") };
            self.i += 1;
            if self.op("(") {
                e = Expr::Call(e.into(), n, self.args()?);
            } else if let Expr::Path(p) = &mut e {
                p.push(n)
            } else {
                return err("a field is read from a path only");
            }
        }
        Ok(e)
    }
}

fn whole<T>(t: &[Tok], read: impl FnOnce(&mut P) -> R<T>) -> R<T> {
    let mut p = P { t: t.to_vec(), i: 0 };
    let x = read(&mut p)?;
    if p.i < t.len() { err("there is more after the end of the expression") } else { Ok(x) }
}

pub fn parse(s: &str) -> R<Expr> {
    whole(&lex(s)?, P::cond)
}

pub fn parse_act(s: &str) -> R<Act> {
    let t = lex(s)?;
    if let (Some(Tok::Id(f)), Some(Tok::Op("("))) = (t.first(), t.get(1)) {
        return Ok(Act::Own(f.clone(), whole(&t[2..], P::args)?));
    }
    if let Some(k) = t.iter().position(|x| *x == Tok::Op("=")) {
        return Ok(Act::Set(whole(&t[..k], P::cond)?, whole(&t[k + 1..], P::cond)?));
    }
    match whole(&t, P::cond)? {
        Expr::Call(l, m, mut a) => match (m.as_str(), a.len()) {
            ("push", 0) => Ok(Act::Push(*l)),
            ("remove", 1) => Ok(Act::Remove(*l, a.remove(0))),
            ("move", 2) => match a.pop() {
                Some(Expr::Int(n)) => Ok(Act::Move(*l, a.remove(0), n)),
                _ => err("move takes an item and a whole number"),
            },
            _ => Err((
                format!("`{m}` is not a change a view can make"),
                Some("use `=`, push(), remove(item), move(item, n), or name a function the component's .ts exports".into()),
            )),
        },
        _ => Err((
            "this reads a value and changes nothing".into(),
            Some("write `path = value`, or call push(), remove(item) or move(item, n)".into()),
        )),
    }
}
