use crate::expr::{Act, js};
use crate::ir::{Kind, Part, Plan};
use crate::{Shape, Ty};
use std::collections::BTreeSet;

pub fn module(p: &Plan) -> String {
    let mut use_: BTreeSet<&str> = ["live"].into();
    let mut rows = vec![];
    for (q, scope) in &p.parts {
        let a = scope.join(",");
        rows.push(match q {
            Part::Text(e) => {
                use_.insert("text");
                format!("text(({a})=>{})", js(e))
            }
            Part::Attr(n, e) => {
                use_.insert("attr");
                format!("attr({n:?},({a})=>{})", js(e))
            }
            Part::When(e) => {
                use_.insert("when");
                format!("when(({a})=>{})", js(e))
            }
            Part::Each(e) => {
                use_.insert("each");
                format!("each(({a})=>{})", js(e))
            }
            Part::Bind(e, k) => {
                let f = match k {
                    Kind::Check => "check",
                    Kind::Member => "member",
                    Kind::Choice => "choice",
                    Kind::Int => "number",
                    _ => "field",
                };
                use_.insert(f);
                format!("{f}(({a})=>{0},($,{a})=>{0}=$)", js(e))
            }
            Part::On(ev, act, blank) => {
                use_.insert("on");
                format!(
                    "on({ev:?},({a})=>{})",
                    match act {
                        Act::Set(l, r) => format!("{}={}", js(l), js(r)),
                        Act::Push(l) => {
                            use_.insert("add");
                            format!("add({},{})", js(l), blank.as_ref().map_or("\"\"".into(), |b| b.blank.to_string()))
                        }
                        Act::Remove(l, i) => {
                            use_.insert("drop");
                            format!("drop({},{})", js(l), js(i))
                        }
                        Act::Move(l, i, n) => {
                            use_.insert("move");
                            format!("move({},{},{n})", js(l), js(i))
                        }
                        Act::Own(f, v) => format!("{f}({})", v.iter().map(js).collect::<Vec<_>>().join(",")),
                    }
                )
            }
        });
    }
    let body = rows.join(",\n  ");
    for f in ["trim", "count"] {
        if body.contains(&format!("{f}(")) {
            use_.insert(f);
        }
    }
    let own: BTreeSet<_> = p.own.iter().cloned().collect();
    let own = if own.is_empty() {
        String::new()
    } else {
        format!("import {{{}}} from \"./{}.ts\";\n", own.into_iter().collect::<Vec<_>>().join(","), p.name)
    };
    format!(
        "import {{{}}} from \"@surface/live\";\n{own}export const mount=live([\n  {body}\n]);\n",
        use_.into_iter().collect::<Vec<_>>().join(",")
    )
}

pub fn types(p: &Plan) -> String {
    let mut seen = BTreeSet::new();
    let mut o = String::new();
    for (_, t) in &p.live {
        decl(t, &mut seen, &mut o)
    }
    o
}
fn ts(t: &Ty) -> String {
    match t {
        Ty::Str | Ty::View => "string".into(),
        Ty::Wrong => "Record<string, string>".into(),
        Ty::Int => "number".into(),
        Ty::Bool => "boolean".into(),
        Ty::Moment => "number".into(),
        Ty::Money => "{ minor: number; currency: string }".into(),
        Ty::List(t) => format!("{}[]", ts(t)),
        Ty::Enum(n, _) => n.clone(),
        Ty::Struct(s) => s.name.clone(),
    }
}
fn decl(t: &Ty, seen: &mut BTreeSet<String>, o: &mut String) {
    match t {
        Ty::List(t) => decl(t, seen, o),
        Ty::Enum(n, v) => {
            if seen.insert(n.clone()) {
                o.push_str(&format!("export type {n} = {};\n", v.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(" | ")))
            }
        }
        Ty::Struct(Shape { name, fields, .. }) => {
            if seen.insert(name.clone()) {
                o.push_str(&format!(
                    "export type {name} = {{\n{}}};\n",
                    fields.iter().map(|(n, t)| format!("  {n}: {};\n", ts(t))).collect::<String>()
                ));
                fields.iter().for_each(|f| decl(&f.1, seen, o));
            }
        }
        _ => {}
    }
}
