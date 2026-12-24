use crate::held::tag_end;
use std::{collections::HashMap, sync::Mutex};

#[derive(Default)]
pub(super) struct Shown(Mutex<HashMap<(String, String), String>>);
impl Shown {
    pub(super) fn remember(&self, page: &str, html: &str) {
        let mut shown = self.0.lock().unwrap();
        for (id, is) in heads(html) {
            shown.insert((page.split('?').next().unwrap_or("").into(), id.into()), is);
        }
    }
    pub(super) fn compare(&self, page: &str, id: &str, html: &str, from: &str) {
        let Some((_, now)) = heads(html).into_iter().find(|h| h.0 == id) else { return };
        if let Some(was) = self.0.lock().unwrap().get(&(page.into(), id.into())).filter(|w| **w != now) {
            eprintln!(
                "`{id}` is drawn as {was} on {page}, and as {now} in the answer from {from}. Make it a part, and use that part in both"
            )
        }
    }
}

fn heads(html: &str) -> Vec<(&str, String)> {
    let of = |tag: &'_ str, n: &str| -> Option<String> {
        tag.split_once(&format!(" {n}=\"")).and_then(|x| x.1.split_once('"')).map(|x| format!("{n}=\"{}\"", x.0))
    };
    let mut out = vec![];
    let mut at = 0;
    while let Some(lt) = html[at..].find('<') {
        let from = at + lt;
        if html[from..].starts_with("<!--") {
            let Some(end) = html[from + 4..].find("-->") else { break };
            at = from + 4 + end + 3;
            continue;
        }
        let Some(end) = tag_end(&html[from..]) else { break };
        let tag = &html[from + 1..from + end];
        at = from + end + 1;
        let Some(id) = tag.split_once(" id=\"").and_then(|x| x.1.split_once('"')).map(|x| x.0) else { continue };
        out.push((
            id,
            format!(
                "<{}>",
                [tag.split(' ').next().map(String::from), of(tag, "class"), of(tag, "role")]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        ));
    }
    out
}
