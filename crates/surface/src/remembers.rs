use crate::http::cookie;
use axum::http::HeaderMap;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::collections::BTreeMap;

/// Cookies a page shows on `<html>`, such as `scheme` as `data-scheme`, and the values each may have.
#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(try_from = "BTreeMap<String, Vec<String>>")]
pub struct Remembers(BTreeMap<String, Vec<String>>);

const TAKEN: [&str; 5] = ["build", "dev", "from", "holds", "kind"];

impl TryFrom<BTreeMap<String, Vec<String>>> for Remembers {
    type Error = String;
    fn try_from(all: BTreeMap<String, Vec<String>>) -> Result<Remembers, String> {
        let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        for (name, values) in &all {
            if TAKEN.contains(&&**name) {
                return Err(format!("remembers: `data-{name}` is the framework's own, so call it something else"));
            }
            if let Some(odd) = [name].into_iter().chain(values).find(|s| !plain(s)) {
                return Err(format!("remembers: `{odd}` may hold only small letters, digits and `-`"));
            }
        }
        Ok(Remembers(all))
    }
}

impl Remembers {
    pub fn attrs(&self, h: &HeaderMap) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().filter_map(|(name, values)| Some((&**name, &**values.iter().find(|v| *v == cookie(h, name))?)))
    }
    /// Does the same in the browser, for a page that is kept and sent to everyone. It has to run before the page is painted.
    pub fn script(&self) -> Option<(String, String)> {
        if self.0.is_empty() {
            return None;
        }
        let all = serde_json::to_string(&self.0).expect("names and values are plain text");
        let script = format!(
            "for(const[n,v]of Object.entries({all})){{const c=document.cookie.split(\"; \").find(c=>c.startsWith(n+\"=\"))?.slice(n.length+1);v.includes(c)&&document.documentElement.setAttribute(\"data-\"+n,c)}}"
        );
        let hash = base64::prelude::BASE64_STANDARD.encode(sha2::Sha256::digest(script.as_bytes()));
        Some((script, hash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Result<Remembers, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn only_a_listed_value_is_shown() {
        let r = read(r#"{"scheme":["light","dark"]}"#).unwrap();
        let shown = |c: &str| {
            let mut h = HeaderMap::new();
            h.insert("cookie", c.parse().unwrap());
            r.attrs(&h).map(|(n, v)| format!("{n}={v}")).collect::<String>()
        };
        assert_eq!(shown("a=b; scheme=dark"), "scheme=dark");
        assert_eq!(shown("scheme=\"><script>"), "");
        assert_eq!(shown("myscheme=dark"), "");
    }

    #[test]
    fn a_name_or_value_that_could_leave_its_attribute_is_refused() {
        for bad in [r#"{"build":["a"]}"#, r#"{"a b":["a"]}"#, r#"{"scheme":["</script>"]}"#, r#"{"scheme":[""]}"#] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_app_that_remembers_nothing_sends_no_script() {
        assert!(Remembers::default().script().is_none());
    }
}
