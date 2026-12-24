use super::{Comp, pattern, strip};
use crate::{
    Fault, Pos,
    expr::Expr,
    ir::{Ir, Sends, Tag},
};
use std::collections::{BTreeMap, BTreeSet};

enum Sent {
    Form { id: Option<String>, to: Vec<String>, files: bool },
    Field { form: Option<String>, inside: Option<usize>, name: String, must: bool, file: bool },
    Elsewhere { form: Option<String>, inside: Option<usize>, to: String },
}
fn gather(ns: &[Ir], inside: Option<usize>, sure: bool, out: &mut Vec<Sent>) {
    let shape = |t: &Tag, n: &str| {
        t.plain
            .iter()
            .find(|a| a.0 == n)
            .map(|a| a.1.clone().unwrap_or_default())
            .or_else(|| t.attrs.iter().find(|a| a.0 == n).map(|a| fixed(&a.1)))
    };
    for n in ns {
        match n {
            Ir::Group(w, e, k) => gather(k, inside, sure && w.is_none() && e.is_none(), out),
            Ir::El(t) => {
                let sure = sure && t.when.is_none() && t.each.is_none();
                if t.tag == "form" {
                    let posts = shape(t, "method").as_deref() == Some("post");
                    if posts {
                        out.push(Sent::Form {
                            files: shape(t, "enctype").as_deref() == Some("multipart/form-data"),
                            id: shape(t, "id"),
                            to: std::iter::once(shape(t, "action").unwrap_or_default()).chain(shape(t, "data-draft")).collect(),
                        })
                    }
                    let form = posts.then(|| out.len() - 1);
                    gather(&t.kids, form, true, out);
                    continue;
                }
                if matches!(t.tag.as_str(), "input" | "select" | "textarea" | "button") {
                    let form = shape(t, "form");
                    if let Some(name) = shape(t, "name") {
                        out.push(Sent::Field {
                            form: form.clone(),
                            inside,
                            name,
                            must: sure && shape(t, "required").is_some(),
                            file: shape(t, "type").as_deref() == Some("file"),
                        })
                    }
                    if let Some(to) = shape(t, "formaction") {
                        out.push(Sent::Elsewhere { form, inside, to })
                    }
                }
                gather(&t.kids, inside, sure, out)
            }
            _ => {}
        }
    }
}

fn fixed(e: &Expr) -> String {
    match strip(e) {
        Expr::Show(x, _) => fixed(x),
        Expr::Path(_) => "*".into(),
        x => pattern(x),
    }
}

impl Comp<'_> {
    pub(super) fn sends(&mut self) {
        let page = self.p.name.clone();
        let at = |to: String| if to.starts_with('/') { to } else { format!("{page}: {to}") };
        let mut found = vec![];
        gather(&self.p.ir, None, true, &mut found);
        let owner = |id: &String| found.iter().position(|f| matches!(f, Sent::Form { id: Some(i), .. } if i == id));
        let mut forms: BTreeMap<usize, (BTreeSet<String>, BTreeMap<String, bool>)> = BTreeMap::new();
        let without_files = |f: &Sent| match f {
            Sent::Field { form, inside, file: true, .. } => {
                form.as_ref().map_or(*inside, owner).is_some_and(|i| matches!(found[i], Sent::Form { files: false, .. }))
            }
            _ => false,
        };
        if found.iter().any(without_files) {
            self.faults.push(Fault::new(
                &self.p.file,
                Pos::START,
                "form",
                "a file is chosen in a form that sends only its name".into(),
                Some("add enctype=\"multipart/form-data\" to the form".into()),
            ))
        }
        for (i, f) in found.iter().enumerate() {
            match f {
                Sent::Form { to, .. } => forms.entry(i).or_default().0.extend(to.iter().cloned().map(at)),
                Sent::Field { form, inside, name, must, .. } => {
                    if let Some(f) = form.as_ref().map_or(*inside, owner) {
                        *forms.entry(f).or_default().1.entry(name.clone()).or_default() |= must
                    }
                }
                Sent::Elsewhere { form, inside, to } => {
                    if let Some(f) = form.as_ref().map_or(*inside, owner) {
                        forms.entry(f).or_default().0.insert(at(to.clone()));
                    }
                }
            }
        }
        self.p.sends = forms
            .into_values()
            .flat_map(|(to, fields)| to.into_iter().map(move |action| Sends { action, fields: fields.clone() }))
            .collect();
    }
}
