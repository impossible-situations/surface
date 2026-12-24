use crate::{
    ir::{Ir, VOID},
    render::{attr, esc},
};

pub(super) fn join(ir: Vec<Ir>) -> Vec<Ir> {
    let mut out = vec![];
    ir.into_iter().for_each(|n| one(n, &mut out));
    out
}
fn raw(s: &str, out: &mut Vec<Ir>) {
    if let Some(Ir::Raw(l)) = out.last_mut() { l.push_str(s) } else { out.push(Ir::Raw(s.into())) }
}
fn one(n: Ir, out: &mut Vec<Ir>) {
    match n {
        Ir::Text(t) => {
            let mut s = String::new();
            esc(&t, &mut s);
            raw(&s, out)
        }
        Ir::Group(None, None, k) => k.into_iter().for_each(|n| one(n, out)),
        Ir::Group(w, e, k) => out.push(Ir::Group(w, e, join(k))),
        Ir::El(t) if t.root.is_some() => out.push(Ir::El(t)),
        Ir::El(mut t)
            if t.bind.is_some()
                || !t.spots.is_empty()
                || t.live_text.is_some()
                || t.when.as_ref().is_some_and(|w| w.1.is_some())
                || t.each.as_ref().is_some_and(|e| e.2.is_some()) =>
        {
            t.kids = join(std::mem::take(&mut t.kids));
            out.push(Ir::El(t))
        }
        Ir::El(t) => {
            let t = *t;
            let mut made = vec![];
            let mut open = format!("<{}", t.tag);
            if !t.islands.is_empty() {
                attr("data-island", &t.islands.join(" "), &mut open)
            }
            if t.idle {
                attr("data-load", "idle", &mut open)
            }
            for (n, x) in &t.plain {
                attr(n, x.as_deref().unwrap_or(""), &mut open)
            }
            raw(&open, &mut made);
            for (n, e, _) in t.attrs {
                made.push(Ir::Attr(n, e))
            }
            raw(">", &mut made);
            if !VOID.contains(&t.tag.as_str()) {
                t.kids.into_iter().for_each(|n| one(n, &mut made));
                raw(&format!("</{}>", t.tag), &mut made)
            }
            if t.when.is_none() && t.each.is_none() {
                for n in made {
                    if let Ir::Raw(s) = &n { raw(s, out) } else { out.push(n) }
                }
            } else {
                out.push(Ir::Group(t.when.map(|w| w.0), t.each.map(|e| (e.0, e.1)), made))
            }
        }
        n => out.push(n),
    }
}
