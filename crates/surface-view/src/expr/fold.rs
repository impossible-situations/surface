use super::{BinOp, Expr};

pub fn subst(e: &Expr, f: &mut dyn FnMut(&[String]) -> Option<Expr>) -> Expr {
    let mut s = |x: &Expr| Box::new(subst(x, f));
    match e {
        Expr::Path(p) => f(p).unwrap_or_else(|| e.clone()),
        Expr::Not(a) => Expr::Not(s(a)),
        Expr::Bin(o, a, b) => Expr::Bin(*o, s(a), s(b)),
        Expr::Cond(a, b, c) => Expr::Cond(s(a), s(b), s(c)),
        Expr::Call(a, m, v) => Expr::Call(s(a), m.clone(), v.iter().map(|x| *s(x)).collect()),
        Expr::Concat(v) => Expr::Concat(v.iter().map(|x| *s(x)).collect()),
        Expr::As(a, t) => Expr::As(s(a), t.clone()),
        Expr::Show(a, k) => Expr::Show(s(a), *k),
        _ => e.clone(),
    }
}

pub fn fold(e: Expr) -> Expr {
    let f = |x: Box<Expr>| fold(*x);
    match e {
        Expr::As(x, t) => match f(x) {
            x @ (Expr::Str(_) | Expr::Int(_) | Expr::Bool(_)) => x,
            x => Expr::As(x.into(), t),
        },
        Expr::Not(a) => match f(a) {
            Expr::Bool(b) => Expr::Bool(!b),
            a => Expr::Not(a.into()),
        },
        Expr::Cond(c, a, b) => match f(c) {
            Expr::Bool(true) => f(a),
            Expr::Bool(false) => f(b),
            c => Expr::Cond(c.into(), f(a).into(), f(b).into()),
        },
        Expr::Bin(o, a, b) => match (o, f(a), f(b)) {
            (BinOp::And, Expr::Bool(true), x)
            | (BinOp::And, x, Expr::Bool(true))
            | (BinOp::Or, Expr::Bool(false), x)
            | (BinOp::Or, x, Expr::Bool(false)) => x,
            (BinOp::And, Expr::Bool(false), _) | (BinOp::And, _, Expr::Bool(false)) => Expr::Bool(false),
            (BinOp::Or, Expr::Bool(true), _) | (BinOp::Or, _, Expr::Bool(true)) => Expr::Bool(true),
            (BinOp::Eq, Expr::Str(a), Expr::Str(b)) => Expr::Bool(a == b),
            (BinOp::Ne, Expr::Str(a), Expr::Str(b)) => Expr::Bool(a != b),
            (BinOp::Add, Expr::Str(a), Expr::Str(b)) => Expr::Str(a + &b),
            (BinOp::Eq, Expr::Concat(v), Expr::Str(s)) if s.is_empty() && v.iter().any(|x| matches!(x, Expr::Str(s) if !s.is_empty())) => {
                Expr::Bool(false)
            }
            (BinOp::Ne, Expr::Concat(v), Expr::Str(s)) if s.is_empty() && v.iter().any(|x| matches!(x, Expr::Str(s) if !s.is_empty())) => {
                Expr::Bool(true)
            }
            (o, a, b) => Expr::Bin(o, a.into(), b.into()),
        },
        Expr::Call(x, m, a) => match (f(x), m.as_str()) {
            (Expr::Str(s), "is_empty") => Expr::Bool(s.is_empty()),
            (x, _) => Expr::Call(x.into(), m, a.into_iter().map(fold).collect()),
        },
        Expr::Concat(v) => {
            let mut out: Vec<Expr> = vec![];
            for x in v.into_iter().map(fold).flat_map(|x| match x {
                Expr::Concat(v) => v,
                x => vec![x],
            }) {
                if let (Some(Expr::Str(l)), Expr::Str(r)) = (out.last_mut(), &x) { l.push_str(r) } else { out.push(x) }
            }
            out.retain(|x| !matches!(x, Expr::Str(s) if s.is_empty()));
            match out.len() {
                0 => Expr::Str(String::new()),
                1 if matches!(out[0], Expr::Str(_)) => out.remove(0),
                _ => Expr::Concat(out),
            }
        }
        e => e,
    }
}
