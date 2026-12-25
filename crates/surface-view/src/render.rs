use crate::{
    View,
    expr::{Expr, Vars, eval},
    ir::{Ir, Kind, Plan, Tag, VOID},
    kept::{self, Piece},
    reader::Reader,
};
use serde_json::Value;
use std::{
    borrow::Cow,
    fmt::{self, Write as _},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;
impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("view rendering exceeded its work limit")
    }
}
impl std::error::Error for Stopped {}

pub(crate) struct Out<'p> {
    pub(crate) markdown: bool,
    pub(crate) name: &'p str,
    pub(crate) o: String,
    pub(crate) left: u64,
    pub(crate) spent: usize,
    pub(crate) kept: Option<Vec<Piece>>,
}
type R = Result<(), Stopped>;

pub(crate) fn esc(s: &str, o: &mut String) {
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let to = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => continue,
        };
        o.push_str(&s[from..i]);
        o.push_str(to);
        from = i + 1;
    }
    o.push_str(&s[from..]);
}
fn mark_esc(s: &str, o: &mut String) {
    for c in s.chars() {
        if "\\`*_[]<>#|!".contains(c) {
            o.push('\\')
        }
        o.push(if c.is_control() { ' ' } else { c })
    }
}
pub(crate) fn attr(n: &str, x: &str, o: &mut String) {
    o.push(' ');
    o.push_str(n);
    if !x.is_empty() {
        o.push_str("=\"");
        esc(x, o);
        o.push('"')
    }
}
fn put(n: &str, e: &Expr, v: &Vars<'_>, o: &mut String) {
    let x = eval(e, v);
    match x.flag() {
        Some(b) if n.starts_with("aria-") || n.starts_with("data-") || matches!(n, "draggable" | "spellcheck") => {
            attr(n, if b { "true" } else { "false" }, o)
        }
        Some(false) => {}
        Some(true) => attr(n, "", o),
        None => attr(n, &x.text(), o),
    }
}

pub fn render(p: &Plan, model: &Value, reader: &Reader) -> String {
    within(p, model, reader, u64::MAX).unwrap_or_default()
}

pub fn draw(p: &Plan, model: &Value, reader: &Reader) -> View {
    View(render(p, model, reader))
}

pub fn within(p: &Plan, model: &Value, reader: &Reader, work: u64) -> Result<String, Stopped> {
    let mut v = Vars { names: model.as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), v)).collect(), reader };
    let mut out = Out { markdown: p.markdown, name: &p.name, o: String::with_capacity(8 * 1024), left: work, spent: 0, kept: None };
    out.all(&p.ir, &mut v, false)?;
    Ok(out.o)
}

const ROW: &str = "#row";

impl Out<'_> {
    fn spend(&mut self) -> R {
        let grown = self.o.len().saturating_sub(self.spent) as u64 / 16;
        self.spent = self.o.len();
        self.left = self.left.checked_sub(1 + grown).ok_or(Stopped)?;
        Ok(())
    }
    pub(crate) fn all<'a>(&mut self, ns: &'a [Ir], v: &mut Vars<'a>, blank: bool) -> R {
        ns.iter().try_for_each(|n| self.node(n, v, blank))
    }
    fn node<'a>(&mut self, n: &'a Ir, v: &mut Vars<'a>, blank: bool) -> R {
        self.spend()?;
        if let Some(pieces) = &mut self.kept
            && kept::waits(n, v)
        {
            kept::set_aside(pieces, &mut self.o, n, v, blank);
            return Ok(());
        }
        match n {
            Ir::Raw(t) => self.o.push_str(t),
            Ir::Attr(n, e) => put(n, e, v, &mut self.o),
            Ir::Text(t) if self.markdown => self.o.push_str(t),
            Ir::Text(t) => esc(t, &mut self.o),
            Ir::Print(e) => {
                let s = eval(e, v).text();
                if self.markdown { mark_esc(&s, &mut self.o) } else { esc(&s, &mut self.o) }
            }
            Ir::Drawn(e) => self.o.push_str(&eval(e, v).text()),
            Ir::El(t) => return self.tag(t, v, blank),
            Ir::Group(when, each, kids) => {
                if when.as_ref().is_some_and(|w| !eval(w, v).yes()) {
                    return Ok(());
                }
                let Some((n, e)) = each else { return self.all(kids, v, blank) };
                let at = v.names.len();
                for x in eval(e, v).list() {
                    v.names.push((n.as_str(), x));
                    self.spend()?;
                    self.all(kids, v, blank)?;
                    v.names.truncate(at)
                }
            }
        }
        Ok(())
    }
    fn mark<'a>(&mut self, t: &'a Tag, id: usize, v: &mut Vars<'a>, blank: bool) -> R {
        let _ = write!(self.o, "<template data-l=\"{id}\">");
        if blank || !v.names.iter().any(|x| x.0 == ROW) {
            self.body(t, v, true)?
        }
        self.o.push_str("</template>");
        Ok(())
    }
    fn tag<'a>(&mut self, t: &'a Tag, v: &mut Vars<'a>, blank: bool) -> R {
        if let Some((e, id)) = &t.when {
            if let Some(id) = id {
                self.mark(t, *id, v, blank)?;
                if blank {
                    return Ok(());
                }
            }
            if !eval(e, v).yes() {
                return Ok(());
            }
        }
        let Some((n, e, id)) = &t.each else { return self.body(t, v, blank) };
        if let Some(id) = id {
            self.mark(t, *id, v, blank)?;
            if blank {
                return Ok(());
            }
        }
        let at = v.names.len();
        for x in eval(e, v).list() {
            v.names.push((n.as_str(), x));
            if id.is_some() {
                v.names.push((ROW, &Value::Null))
            }
            self.spend()?;
            self.body(t, v, blank)?;
            v.names.truncate(at);
        }
        Ok(())
    }
    fn body<'a>(&mut self, t: &'a Tag, v: &mut Vars<'a>, blank: bool) -> R {
        let o = &mut self.o;
        o.push('<');
        o.push_str(&t.tag);
        if t.root.is_some() {
            attr("data-live", self.name, o)
        }
        if !t.islands.is_empty() {
            attr("data-island", &t.islands.join(" "), o)
        }
        if t.idle {
            attr("data-load", "idle", o)
        }
        if !t.parts.is_empty() {
            o.push_str(" data-l=\"");
            for (i, id) in t.parts.iter().enumerate() {
                if i > 0 {
                    o.push(' ');
                }
                let _ = write!(o, "{id}");
            }
            o.push('"');
        }
        for (n, x) in &t.plain {
            attr(n, x.as_deref().unwrap_or(""), o)
        }
        for (n, e, live) in &t.attrs {
            if let Some(pieces) = &mut self.kept
                && kept::later(e, v)
            {
                kept::set_aside(pieces, o, &Ir::Attr(n.clone(), e.clone()), v, blank)
            } else if !(*live && blank) {
                put(n, e, v, o)
            }
        }
        let own = || -> Cow<'_, str> {
            t.plain
                .iter()
                .find(|a| a.0 == "value")
                .and_then(|a| a.1.as_deref().map(Cow::from))
                .or_else(|| t.attrs.iter().find(|a| a.0 == "value").map(|a| eval(&a.1, v).text()))
                .unwrap_or_default()
        };
        let mut area = None;
        if let Some((e, k, live)) = &t.bind
            && !(*live && blank)
            && v.names.iter().any(|x| matches!(e, Expr::Path(p) if p[0] == x.0))
        {
            let x = eval(e, v);
            match k {
                Kind::Text | Kind::Int if t.tag == "textarea" => area = Some(x.text()),
                Kind::Text | Kind::Int => attr("value", &x.text(), o),
                Kind::Check => {
                    if x.yes() {
                        attr("checked", "", o)
                    }
                }
                Kind::Member => {
                    let own = own();
                    if x.list().iter().any(|i| crate::expr::V::Held(i).text() == own) {
                        attr("checked", "", o)
                    }
                }
                Kind::Choice => {
                    if x.text() == own() {
                        attr("checked", "", o)
                    }
                }
                Kind::Pick => {
                    if t.tag == "option" && x.text() == own() {
                        attr("selected", "", o)
                    }
                }
            }
        }
        o.push('>');
        if VOID.contains(&t.tag.as_str()) {
            return Ok(());
        }
        if let Some(names) = &t.root {
            let m: serde_json::Map<String, Value> =
                names.iter().map(|n| (n.clone(), v.names.iter().rev().find(|x| x.0 == *n).map_or(Value::Null, |x| x.1.clone()))).collect();
            o.push_str("<script type=\"application/json\">");
            o.push_str(&Value::Object(m).to_string().replace('<', "\\u003c"));
            o.push_str("</script>");
        }
        if let Some(a) = area {
            if a.starts_with('\n') {
                o.push('\n')
            }
            esc(&a, o)
        }
        if let Some(e) = &t.live_text
            && !blank
        {
            esc(&eval(e, v).text(), o)
        }
        self.all(&t.kids, v, blank)?;
        self.o.push_str("</");
        self.o.push_str(&t.tag);
        self.o.push('>');
        Ok(())
    }
}
