use super::{Expr, Form};
use std::collections::BTreeSet;

pub(crate) struct Js<'a> {
    pub scope: &'a [String],
    pub uses: &'a mut BTreeSet<&'static str>,
}
impl Js<'_> {
    pub(crate) fn given(&self) -> String {
        (0..self.scope.len()).map(|i| format!("_{i}")).collect::<Vec<_>>().join(",")
    }
    fn path(&self, p: &[String]) -> String {
        let i = self.scope.iter().rposition(|n| *n == p[0]).expect("the plan names what is in scope");
        std::iter::once(&format!("_{i}")).chain(&p[1..]).cloned().collect::<Vec<_>>().join(".")
    }
    pub(crate) fn of(&mut self, e: &Expr) -> String {
        let q = |s: &str| serde_json::to_string(s).unwrap();
        match e {
            Expr::Str(s) => q(s),
            Expr::Int(n) if *n < 0 => format!("({n})"),
            Expr::Int(n) => n.to_string(),
            Expr::Bool(b) => b.to_string(),
            Expr::Path(p) => self.path(p),
            Expr::Not(a) => format!("!({})", self.of(a)),
            Expr::Cond(a, b, c) => format!("({}?{}:{})", self.of(a), self.of(b), self.of(c)),
            Expr::Bin(o, a, b) => format!("({}{}{})", self.of(a), o.js(), self.of(b)),
            Expr::Call(x, m, a) => match m.as_str() {
                "len" => format!("{}.length", self.of(x)),
                "is_empty" => format!("((v)=>Array.isArray(v)||typeof v===\"string\"?!v.length:!Object.keys(v).length)({})", self.of(x)),
                "count" => {
                    self.uses.insert("count");
                    format!("count({},{},{})", self.of(x), self.of(&a[0]), self.of(&a[1]))
                }
                "at" => format!("((o,k)=>Object.hasOwn(o,k)?o[k]:\"\")({},{})", self.of(x), self.of(&a[0])),
                "above" => format!("((a,b)=>a.currency===b.currency&&a.minor>b.minor)({},{})", self.of(x), self.of(&a[0])),
                "trim" => {
                    self.uses.insert("trim");
                    format!("trim({})", self.of(x))
                }
                "contains" => format!("{}.includes({})", self.of(x), self.of(&a[0])),
                _ => "undefined".into(),
            },
            Expr::Concat(v) => format!("(\"\"+{})", v.iter().map(|x| self.of(x)).collect::<Vec<_>>().join("+")),
            Expr::Show(x, Form::Encoded) => format!("encodeURIComponent({})", self.of(x)),
            Expr::As(x, _) | Expr::Show(x, _) => self.of(x),
        }
    }
}
