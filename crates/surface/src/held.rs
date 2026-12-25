use crate::shelf::Shelf;
use memchr::memmem::Finder;
use std::{
    borrow::Cow,
    hash::{BuildHasher, DefaultHasher, Hash, Hasher, RandomState},
    sync::{Arc, Mutex, OnceLock},
};
use surface_view::ir::VOID;

pub(crate) struct Outline {
    whole: u64,
    marks: Vec<(u64, u64)>,
}

pub(crate) struct Drawn<'a> {
    pub html: Cow<'a, str>,
    outline: OnceLock<Option<Arc<Outline>>>,
    short: Mutex<Option<(u64, Arc<str>)>>,
}
impl<'a> Drawn<'a> {
    pub(crate) fn new(html: impl Into<Cow<'a, str>>) -> Drawn<'a> {
        Drawn { html: html.into(), outline: OnceLock::new(), short: Mutex::default() }
    }
}

pub(crate) struct Keyed(u64);
impl BuildHasher for Keyed {
    type Hasher = DefaultHasher;
    fn build_hasher(&self) -> DefaultHasher {
        let mut h = DefaultHasher::new();
        h.write_u64(self.0);
        h
    }
}

pub(crate) struct Held {
    by: Keyed,
    kept: Mutex<Shelf<u64, Arc<Outline>>>,
    id: Name,
    key: Name,
}

pub(crate) struct Sent {
    pub is: String,
    pub short: Option<Arc<str>>,
}

struct Open<'a, H> {
    tag: &'a str,
    from: usize,
    path: u64,
    nodes: u64,
    keyed: Option<H>,
}

pub(crate) fn tag_end(s: &str) -> Option<usize> {
    let mut quote = 0u8;
    for (i, b) in s.bytes().enumerate() {
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
    }
    None
}

fn moves(html: &str) -> bool {
    html.contains(" data-live=\"") || html.contains(" data-stream=\"")
}
const SMALL: usize = 1024;
const SPARE: usize = 48;

struct Name(Finder<'static>);
impl Name {
    fn new(start: &'static str) -> Name {
        Name(Finder::new(start))
    }
    fn of<'a>(&self, tag: &'a str) -> Option<&'a str> {
        let from = self.0.find(tag.as_bytes())? + self.0.needle().len();
        tag[from..].split_once('"').map(|x| x.0)
    }
}

impl Held {
    pub(crate) fn new(most: usize, key: Option<&[u8]>) -> Held {
        Held {
            by: Keyed(key.map_or_else(
                || RandomState::new().hash_one(0),
                |k| {
                    let mut h = DefaultHasher::new();
                    k.hash(&mut h);
                    h.finish()
                },
            )),
            kept: Mutex::new(Shelf::new(most)),
            id: Name::new(" id=\""),
            key: Name::new(" data-key=\""),
        }
    }

    pub(crate) fn send(&self, d: &Drawn<'_>, had: Option<&str>, small: bool) -> Option<Sent> {
        let html = &*d.html;
        if html.len() < SMALL {
            return (small && !moves(html)).then(|| Sent { is: format!("{:x}", self.by.hash_one(html)), short: None });
        }
        let had = had.and_then(|h| u64::from_str_radix(h, 16).ok()).and_then(|h| self.kept.lock().unwrap().find(&h));
        let mut first = None;
        let outline = d
            .outline
            .get_or_init(|| {
                let (outline, short) = (!moves(html)).then(|| self.outline(html, had.as_deref()))??;
                first = Some(short);
                Some(Arc::new(outline))
            })
            .clone()?;
        self.kept.lock().unwrap().keep(outline.whole, outline.clone(), outline.marks.len());
        let short = had.and_then(|had| {
            let mut last = d.short.lock().unwrap();
            if let Some((_, s)) = last.as_ref().filter(|l| l.0 == had.whole) {
                return Some(s.clone());
            }
            let s: Arc<str> = first.map_or_else(|| Some(self.outline(html, Some(&had))?.1), Some)?.into();
            *last = Some((had.whole, s.clone()));
            Some(s)
        });
        Some(Sent { is: format!("{:x}", outline.whole), short })
    }

    fn outline(&self, html: &str, had: Option<&Outline>) -> Option<(Outline, String)> {
        let mix = |a: u64, b: &str| self.by.hash_one((a, b));
        let mut open: Vec<Open<'_, _>> = vec![Open { tag: "", from: 0, path: 0, nodes: 0, keyed: None }];
        let (mut marks, mut short, mut at, mut roots, mut told) =
            (vec![], String::with_capacity(if had.is_some() { html.len() } else { 0 }), 0, 0, 0);
        let mut tell = |open: &mut Vec<Open<'_, _>>, to: usize| {
            if let Some(h) = open.iter_mut().rev().find_map(|o| o.keyed.as_mut()) {
                Hasher::write(h, &html.as_bytes()[told..to])
            }
            told = to;
        };
        let said = |short: &mut String, s: &str| {
            if had.is_some() {
                short.push_str(s)
            }
        };
        while at < html.len() {
            let Some(lt) = html[at..].find('<') else {
                let on = open.last_mut()?;
                on.nodes = mix(on.nodes, "#");
                said(&mut short, &html[at..]);
                tell(&mut open, html.len());
                break;
            };
            if lt > 0 {
                let on = open.last_mut()?;
                on.nodes = mix(on.nodes, "#");
                said(&mut short, &html[at..at + lt]);
            }
            let from = at + lt;
            if html[from..].starts_with("<!--") {
                let end = html[from + 4..].find("-->")?;
                let to = from + 4 + end + 3;
                said(&mut short, &html[from..to]);
                at = to;
                continue;
            }
            let to = from + tag_end(&html[from..])? + 1;
            let all = &html[from..to];
            at = to;
            if all.starts_with("</") {
                said(&mut short, all);
                if open.last()?.keyed.is_some() {
                    tell(&mut open, to)
                }
                let done = open.pop().filter(|o| !open.is_empty() && all[2..].strip_prefix(o.tag) == Some(">"))?;
                self.close(done, &mut open, &mut marks, &mut short, had);
                continue;
            }
            let tag = &all[1..1 + all[1..].find([' ', '>', '/'])?];
            roots += (open.len() == 1) as usize;
            let on = open.last_mut()?;
            let key = self.id.of(all).or_else(|| self.key.of(all)).filter(|k| !k.is_empty());
            let path = match key {
                Some(k) => mix(on.path, k),
                None => {
                    on.nodes = mix(on.nodes, tag);
                    mix(on.path ^ on.nodes, "")
                }
            };
            if key.is_some() {
                tell(&mut open, from)
            }
            open.push(Open { tag, from: short.len(), path, nodes: 0, keyed: key.map(|_| self.by.build_hasher()) });
            said(&mut short, all);
            if VOID.contains(&tag) || all.ends_with("/>") {
                if key.is_some() {
                    tell(&mut open, to)
                }
                let done = open.pop()?;
                self.close(done, &mut open, &mut marks, &mut short, had)
            }
        }
        let &(root, whole) = marks.last()?;
        if open.len() != 1 || roots != 1 || root != mix(0, self.id.of(&html[..tag_end(html)?])?) {
            return None;
        }
        marks.sort_unstable();
        for i in 1..marks.len() {
            if marks[i].0 == marks[i - 1].0 {
                (marks[i].1, marks[i - 1].1) = (0, 0)
            }
        }
        Some((Outline { whole, marks }, short))
    }

    fn close<H: Hasher>(
        &self,
        done: Open<'_, H>,
        open: &mut [Open<'_, H>],
        marks: &mut Vec<(u64, u64)>,
        short: &mut String,
        had: Option<&Outline>,
    ) {
        let Some(h) = done.keyed else { return };
        let is = h.finish();
        marks.push((done.path, is));
        if let Some(h) = open.iter_mut().rev().find_map(|o| o.keyed.as_mut()) {
            h.write_u64(is)
        }
        if !had.is_some_and(|o| is != 0 && o.marks.binary_search_by_key(&done.path, |m| m.0).is_ok_and(|i| o.marks[i].1 == is)) {
            return;
        }
        let head = &short[done.from..done.from + tag_end(&short[done.from..]).map_or(0, |i| i + 1)];
        let (name, key) = if let Some(k) = self.id.of(head) { ("id", k) } else { ("data-key", self.key.of(head).unwrap_or("")) };
        if key.is_empty() || short.len() - done.from < SPARE + key.len() + 2 * done.tag.len() {
            return;
        }
        let stub = if VOID.contains(&done.tag) {
            format!("<{0} {name}=\"{key}\" data-same>", done.tag)
        } else {
            format!("<{0} {name}=\"{key}\" data-same></{0}>", done.tag)
        };
        short.truncate(done.from);
        short.push_str(&stub);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn held() -> Held {
        Held::new(1000, None)
    }
    fn sent(h: &Held, html: &str, had: Option<&str>) -> Option<Sent> {
        h.send(&Drawn::new(html), had, false)
    }
    fn page(rows: &[(&str, &str)], before: &str) -> String {
        let long = "x".repeat(120);
        format!(
            "<main id=\"main\">{before}<div><ul>{}</ul></div><p>{}</p></main>",
            rows.iter().map(|(k, v)| format!("<li data-key=\"{k}\"><b>{long}</b>{v}</li>")).collect::<String>(),
            "y".repeat(1000)
        )
    }
    fn turn(h: &Held, a: &str, b: &str) -> String {
        let was = sent(h, a, None).unwrap();
        assert!(was.short.is_none());
        sent(h, b, Some(&was.is)).unwrap().short.unwrap().to_string()
    }

    #[test]
    fn an_answer_leaves_out_what_the_page_holds() {
        let h = held();
        let said = turn(&h, &page(&[("a", "1"), ("b", "2")], ""), &page(&[("a", "1"), ("b", "3")], ""));
        assert!(said.contains("<li data-key=\"a\" data-same></li>"), "{said}");
        assert!(said.contains("</b>3</li>") && !said.contains("data-key=\"b\" data-same"), "{said}");
        let a = page(&[("a", "1")], "");
        assert_eq!(turn(&h, &a, &a), "<main id=\"main\" data-same></main>");
    }
    #[test]
    fn a_row_is_sent_whole_where_the_browser_could_not_tell_its_list() {
        let said = turn(&held(), &page(&[("a", "1")], ""), &page(&[("a", "1")], "<div>new</div>"));
        assert!(!said.contains("data-same"), "{said}");
        let said = turn(&held(), &page(&[("a", "1")], ""), &page(&[("a", "1")], "<div data-key=\"new\">new</div>"));
        assert!(said.contains("data-key=\"a\" data-same"), "a keyed element does not move the ones after it: {said}");
    }
    #[test]
    fn an_unknown_or_forgotten_page_gets_everything() {
        let (h, a) = (Held::new(4, None), page(&[("a", "1")], ""));
        let was = sent(&h, &a, None).unwrap();
        assert!(sent(&h, &a, Some("beef")).unwrap().short.is_none());
        for i in 0..4 {
            sent(&h, &page(&[("a", &i.to_string()), ("b", "")], ""), None);
        }
        assert!(sent(&h, &a, Some(&was.is)).unwrap().short.is_none());
    }
    #[test]
    fn what_changes_by_itself_is_never_held() {
        assert!(sent(&held(), &page(&[("a", "<i data-stream=\"/x\"></i>")], ""), None).is_none());
    }
    #[test]
    fn two_rows_with_one_key_are_never_left_out() {
        let two = |v| page(&[("a", "1"), ("a", v)], "");
        assert!(!turn(&held(), &two("2"), &two("3")).contains("data-same"));
    }
}
