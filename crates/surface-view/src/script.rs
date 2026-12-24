use crate::{
    Shape, Ty,
    expr::{Act, js},
    ir::{Kind, Part, Plan},
};
use std::collections::BTreeSet;

pub fn module(p: &Plan) -> String {
    let mut uses: BTreeSet<&str> = ["live"].into();
    let mut rows = vec![];
    for (spot, scope) in &p.parts {
        let a = scope.join(",");
        let (f, given) = match spot {
            Part::Text(e) => ("text", format!("({a})=>{}", js(e))),
            Part::Attr(n, e) => ("attr", format!("{n:?},({a})=>{}", js(e))),
            Part::When(e) => ("when", format!("({a})=>{}", js(e))),
            Part::Each(e) => ("each", format!("({a})=>{}", js(e))),
            Part::Bind(e, k) => (
                match k {
                    Kind::Check => "check",
                    Kind::Member => "member",
                    Kind::Choice => "choice",
                    Kind::Int => "number",
                    Kind::Text | Kind::Pick => "field",
                },
                format!("({a})=>{0},($,{a})=>{0}=$", js(e)),
            ),
            Part::On(event, act, blank) => ("on", format!("{event:?},({a})=>{}", does(act, blank.as_ref(), &mut uses))),
        };
        uses.insert(f);
        rows.push(format!("{f}({given})"))
    }
    let body = rows.join(",\n  ");
    for f in ["trim", "count"] {
        if body.contains(&format!("{f}(")) {
            uses.insert(f);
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
        uses.into_iter().collect::<Vec<_>>().join(",")
    )
}

fn does(act: &Act, blank: Option<&Shape>, uses: &mut BTreeSet<&str>) -> String {
    let (f, given) = match act {
        Act::Set(l, r) => return format!("{}={}", js(l), js(r)),
        Act::Own(f, v) => return format!("{f}({})", v.iter().map(js).collect::<Vec<_>>().join(",")),
        Act::Push(l) => ("add", format!("{},{}", js(l), blank.map_or("\"\"".into(), |b| b.blank.to_string()))),
        Act::Remove(l, i) => ("drop", format!("{},{}", js(l), js(i))),
        Act::Move(l, i, n) => ("move", format!("{},{},{n}", js(l), js(i))),
    };
    uses.insert(f);
    format!("{f}({given})")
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
        Ty::Struct(Shape { name, fields, .. }) if seen.insert(name.clone()) => {
            o.push_str(&format!(
                "export type {name} = {{\n{}}};\n",
                fields.iter().map(|(n, t)| format!("  {n}: {};\n", ts(t))).collect::<String>()
            ));
            fields.iter().for_each(|f| decl(&f.1, seen, o));
        }
        _ => {}
    }
}
