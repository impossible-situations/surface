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
    html.split('<')
        .skip(1)
        .filter_map(|t| {
            let tag = &t[..t.find('>')?];
            let id = tag.split_once(" id=\"")?.1.split_once('"')?.0;
            Some((
                id,
                format!(
                    "<{}>",
                    [tag.split(' ').next().map(String::from), of(tag, "class"), of(tag, "role")]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            ))
        })
        .collect()
}
