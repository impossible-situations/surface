use super::Set;
use crate::{Fault, Pos, hint, html::Node, ir::Plan, parts::Takes};
use std::collections::BTreeSet;

pub fn agree(html: &Plan, text: &Plan) -> Vec<Fault> {
    let one = |a: &Plan, b: &Plan| {
        a.asks
            .difference(&b.asks)
            .map(|(p, v)| {
                Fault::new(
                    &b.file,
                    Pos::START,
                    "format",
                    format!("{} has a case for `{p}` being `{v}`, and this has none", a.file),
                    Some("say it here too, or handle it in neither".into()),
                )
            })
            .collect::<Vec<_>>()
    };
    let mut out = one(html, text);
    out.extend(one(text, html));
    out
}

pub fn styles(set: &Set, plans: &[Plan]) -> Vec<Fault> {
    fn named(nodes: &[Node], k: &str) -> bool {
        nodes
            .iter()
            .any(|n| matches!(n, Node::El(e) if e.text("class").is_some_and(|c| c.split_whitespace().any(|c| c == k)) || named(&e.kids, k)))
    }
    let mut bad = vec![];
    let used: BTreeSet<&String> = plans.iter().flat_map(|p| &p.comps).collect();
    for (c, s) in set.css.sheets.iter().filter(|(c, _)| used.contains(c)) {
        for (k, pos) in s.classes.iter().map(|(k, c)| (k, &c.pos)) {
            if !plans.iter().any(|p| p.classes.iter().any(|x| x.0 == *c && x.1 == *k))
                && !set.defs.values().any(|d| d.stem == *c && named(&d.kids, k))
            {
                bad.push(Fault::new(&s.file, *pos, "style", format!("no view uses `.{k}`"), Some("delete the rule".into())))
            }
        }
        for (a, v, pos) in &s.states {
            let vs: BTreeSet<String> =
                plans.iter().flat_map(|p| &p.states).filter(|x| x.0 == *c && x.1 == *a).flat_map(|x| x.2.clone()).collect();
            if !vs.is_empty()
                && !vs.contains("*")
                && !vs.contains(v)
                && !set
                    .defs
                    .values()
                    .any(|d| d.stem == *c && d.params.iter().any(|p| matches!(&p.takes, Takes::Values(l) if l.contains(v))))
            {
                bad.push(Fault::new(
                    &s.file,
                    *pos,
                    "style",
                    format!("`{a}` is never `{v}`"),
                    hint(v, &vs)
                        .or(Some(format!("it is one of {}", vs.iter().filter(|v| !v.is_empty()).cloned().collect::<Vec<_>>().join(", ")))),
                ))
            }
        }
    }
    bad
}
