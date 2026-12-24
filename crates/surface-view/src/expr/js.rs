use super::{Expr, Form};

pub fn js(e: &Expr) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap();
    match e {
        Expr::Str(s) => q(s),
        Expr::Int(n) if *n < 0 => format!("({n})"),
        Expr::Int(n) => n.to_string(),
        Expr::Bool(b) => b.to_string(),
        Expr::Path(p) => p.join("."),
        Expr::Not(a) => format!("!({})", js(a)),
        Expr::Cond(a, b, c) => format!("({}?{}:{})", js(a), js(b), js(c)),
        Expr::Bin(o, a, b) => format!(
            "({}{}{})",
            js(a),
            match *o {
                "==" => "===",
                "!=" => "!==",
                o => o,
            },
            js(b)
        ),
        Expr::Call(x, m, a) => match m.as_str() {
            "len" => format!("{}.length", js(x)),
            "is_empty" => format!("!{}.length", js(x)),
            "count" => format!("count({},{},{})", js(x), js(&a[0]), js(&a[1])),
            "at" => format!("({}[{}]??\"\")", js(x), js(&a[0])),
            "above" => format!("((a,b)=>a.currency===b.currency&&a.minor>b.minor)({},{})", js(x), js(&a[0])),
            "trim" => format!("trim({})", js(x)),
            _ => format!("{}.includes({})", js(x), js(&a[0])),
        },
        Expr::Concat(v) => format!("\"\"+{}", v.iter().map(js).collect::<Vec<_>>().join("+")),
        Expr::Show(x, Form::Encoded) => format!("encodeURIComponent({})", js(x)),
        Expr::As(x, _) | Expr::Show(x, _) => js(x),
    }
}
