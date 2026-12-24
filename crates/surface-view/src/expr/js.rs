use super::{Expr, Form};
use std::collections::BTreeSet;

pub fn js(e: &Expr) -> String {
    let mut uses = BTreeSet::new();
    js_with(e, &mut uses)
}

pub(crate) fn js_with(e: &Expr, uses: &mut BTreeSet<&'static str>) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap();
    let rec = |x: &Expr, uses: &mut BTreeSet<&'static str>| js_with(x, uses);
    match e {
        Expr::Str(s) => q(s),
        Expr::Int(n) if *n < 0 => format!("({n})"),
        Expr::Int(n) => n.to_string(),
        Expr::Bool(b) => b.to_string(),
        Expr::Path(p) => p.join("."),
        Expr::Not(a) => format!("!({})", rec(a, uses)),
        Expr::Cond(a, b, c) => format!("({}?{}:{})", rec(a, uses), rec(b, uses), rec(c, uses)),
        Expr::Bin(o, a, b) => format!("({}{}{})", rec(a, uses), o.js(), rec(b, uses)),
        Expr::Call(x, m, a) => match m.as_str() {
            "len" => format!("{}.length", rec(x, uses)),
            "is_empty" => format!("((v)=>Array.isArray(v)||typeof v===\"string\"?!v.length:!Object.keys(v).length)({})", rec(x, uses)),
            "count" => {
                uses.insert("count");
                format!("count({},{},{})", rec(x, uses), rec(&a[0], uses), rec(&a[1], uses))
            }
            "at" => format!("((o,k)=>Object.hasOwn(o,k)?o[k]:\"\")({},{})", rec(x, uses), rec(&a[0], uses)),
            "above" => format!("((a,b)=>a.currency===b.currency&&a.minor>b.minor)({},{})", rec(x, uses), rec(&a[0], uses)),
            "trim" => {
                uses.insert("trim");
                format!("trim({})", rec(x, uses))
            }
            "contains" => format!("{}.includes({})", rec(x, uses), rec(&a[0], uses)),
            _ => "undefined".into(),
        },
        Expr::Concat(v) => format!("(\"\"+{})", v.iter().map(|x| rec(x, uses)).collect::<Vec<_>>().join("+")),
        Expr::Show(x, Form::Encoded) => format!("encodeURIComponent({})", rec(x, uses)),
        Expr::As(x, _) | Expr::Show(x, _) => rec(x, uses),
    }
}
