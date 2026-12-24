use crate::{
    Shape, Ty,
    expr::{Act, js_with},
    ir::{Kind, Part, Plan},
};
use serde_json::Value;
use std::collections::BTreeSet;

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

pub fn module(p: &Plan) -> String {
    let mut uses: BTreeSet<&'static str> = ["live"].into();
    let mut rows = vec![];
    for (spot, scope) in &p.parts {
        let a = scope.join(",");
        let (f, given) = match spot {
            Part::Text(e) => ("text", format!("({a})=>{}", js_with(e, &mut uses))),
            Part::Attr(n, e) => ("attr", format!("{},({a})=>{}", quote(n), js_with(e, &mut uses))),
            Part::When(e) => ("when", format!("({a})=>{}", js_with(e, &mut uses))),
            Part::Each(e) => ("each", format!("({a})=>{}", js_with(e, &mut uses))),
            Part::Bind(e, k) => (
                match k {
                    Kind::Check => "check",
                    Kind::Member => "member",
                    Kind::Choice => "choice",
                    Kind::Int => "number",
                    Kind::Text | Kind::Pick => "field",
                },
                format!("({a})=>{0},($,{a})=>{0}=$", js_with(e, &mut uses)),
            ),
            Part::On(event, act, blank) => ("on", format!("{},({a})=>{}", quote(event), does(act, blank.as_ref(), &mut uses))),
        };
        uses.insert(f);
        rows.push(format!("{f}({given})"))
    }
    let body = rows.join(",\n  ");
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

fn does(act: &Act, blank: Option<&Value>, uses: &mut BTreeSet<&'static str>) -> String {
    let (f, given) = match act {
        Act::Set(l, r) => return format!("{}={}", js_with(l, uses), js_with(r, uses)),
        Act::Own(f, v) => return format!("{f}({})", v.iter().map(|e| js_with(e, uses)).collect::<Vec<_>>().join(",")),
        Act::Push(l) => ("add", format!("{},{}", js_with(l, uses), blank.map_or("\"\"".into(), Value::to_string))),
        Act::Remove(l, i) => ("drop", format!("{},{}", js_with(l, uses), js_with(i, uses))),
        Act::Move(l, i, n) => ("move", format!("{},{},{n}", js_with(l, uses), js_with(i, uses))),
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
                o.push_str(&format!("export type {n} = {};\n", v.iter().map(|x| quote(x)).collect::<Vec<_>>().join(" | ")))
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
