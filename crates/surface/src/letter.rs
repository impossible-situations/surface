use crate::{Surface, ViewModel, held::tag_end, http::escape};
use surface_view::reader::Reader;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Letter {
    pub html: String,
    pub text: Option<String>,
}

fn qualify_tag(tag: &str, site: &str, out: &mut String) {
    let mut rest = tag;
    while let Some((i, attr)) = [" href=\"/", " src=\"/"].into_iter().filter_map(|p| rest.find(p).map(|i| (i, p))).min_by_key(|(i, _)| *i) {
        let after = i + attr.len();
        out.push_str(&rest[..after - 1]);
        if !rest[after..].starts_with('/') {
            out.push_str(site);
        }
        out.push('/');
        rest = &rest[after..];
    }
    out.push_str(rest);
}

fn qualify(html: &str, site: &str) -> String {
    let site = escape(site.trim_end_matches('/'));
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    while let Some(lt) = html[at..].find('<') {
        let from = at + lt;
        out.push_str(&html[at..from]);
        if html[from..].starts_with("<!--") {
            let Some(end) = html[from + 4..].find("-->") else {
                out.push_str(&html[from..]);
                return out;
            };
            let to = from + 4 + end + 3;
            out.push_str(&html[from..to]);
            at = to;
            continue;
        }
        let Some(end) = tag_end(&html[from..]) else {
            out.push_str(&html[from..]);
            return out;
        };
        let to = from + end + 1;
        qualify_tag(&html[from..to], &site, &mut out);
        at = to;
    }
    out.push_str(&html[at..]);
    out
}

impl Surface {
    pub fn letter<T: ViewModel>(&self, title: &str, model: &T, reader: &Reader, site: &str) -> Letter {
        let (body, css, text) = self.letter_parts(model, reader);
        let title = escape(title);
        Letter {
            html: format!(
                "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"color-scheme\" content=\"light\"><title>{title}</title><style>{css}</style></head><body>{}</body></html>",
                escape(&reader.language),
                qualify(&body, site)
            ),
            text,
        }
    }
}
