use super::{Bit, Styles, scan};
use lightningcss::{
    stylesheet::{MinifyOptions, ParserOptions, PrinterOptions, StyleSheet},
    targets::{Browsers, Targets},
};
use std::collections::{BTreeMap, BTreeSet};

const LETTER: &[&str] = &["body", "h1", "h2", "h3", "strong", "th", "a", "small", "p", "table", "td", "ul", "ol", "li"];

impl Styles {
    pub fn letter(&self, comps: &BTreeSet<String>, utils: &BTreeSet<String>) -> Result<String, String> {
        let known = roots(&self.token_src);
        let mut own = String::new();
        let mut depth = 0usize;
        let mut keep = false;
        scan(&self.base_src, &mut |b| match b {
            Bit::Open(_, sel) => {
                if depth == 0 && !sel.starts_with('@') && sel.split(',').all(|s| LETTER.contains(&s.trim())) {
                    keep = true;
                    own.push_str(sel);
                    own.push('{');
                }
                depth += 1;
            }
            Bit::Decl(_, d) => {
                if depth == 1 && keep {
                    own.push_str(d);
                    own.push(';');
                }
            }
            Bit::Close => {
                depth = depth.saturating_sub(1);
                if depth == 0 && keep {
                    own.push('}');
                    keep = false;
                }
            }
        });
        let o = format!("body{{margin:0}}{own}{}{}", self.components(comps), self.utilities(utils));
        let o = light(&settled(&o, &known, 0)?);
        let old = Targets::from(Browsers { chrome: Some(49 << 16), safari: Some(9 << 16), ..Browsers::default() });
        let mut all = StyleSheet::parse(&o, ParserOptions::default()).map_err(|e| e.to_string())?;
        all.minify(MinifyOptions { targets: old, ..MinifyOptions::default() }).map_err(|e| e.to_string())?;
        Ok(in_pixels(
            &all.to_css(PrinterOptions { minify: true, targets: old, ..PrinterOptions::default() }).map_err(|e| e.to_string())?.code,
        ))
    }
}

fn roots(src: &str) -> BTreeMap<String, String> {
    let (mut out, mut open) = (BTreeMap::new(), vec![]);
    scan(src, &mut |b| match b {
        Bit::Open(_, head) => open.push(head.to_string()),
        Bit::Close => {
            open.pop();
        }
        Bit::Decl(_, d) => {
            if let ([only], Some((n, v))) = (open.as_slice(), d.split_once(':'))
                && only == ":root"
            {
                out.insert(n.trim().into(), v.trim().into());
            }
        }
    });
    out
}
fn within(s: &str, from: usize) -> Option<(&str, usize)> {
    let mut depth = 0;
    for (i, c) in s[from..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[from + 1..from + i], from + i + 1));
                }
            }
            _ => {}
        }
    }
    None
}
fn halves(s: &str) -> (&str, Option<&str>) {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return (s[..i].trim(), Some(s[i + 1..].trim())),
            _ => {}
        }
    }
    (s.trim(), None)
}
fn settled(s: &str, known: &BTreeMap<String, String>, deep: u8) -> Result<String, String> {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("var(") {
        let Some((inside, end)) = within(rest, i + 3) else { break };
        let (name, other) = halves(inside);
        let value = known
            .get(name)
            .map(String::as_str)
            .or(other)
            .filter(|_| deep < 16)
            .ok_or_else(|| format!("`{name}` is not known before the page is open, so a letter cannot use it"))?;
        out += &rest[..i];
        out += &settled(value, known, deep + 1)?;
        rest = &rest[end..];
    }
    Ok(out + rest)
}
fn light(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("light-dark(") {
        let Some((inside, end)) = within(rest, i + 10) else { break };
        out += &rest[..i];
        out += &light(halves(inside).0);
        rest = &rest[end..];
    }
    out + rest
}
fn in_pixels(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("rem") {
        let after = rest[i + 3..].chars().next();
        let boundary = after.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        let from = rest[..i].rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |x| x + 1);
        match (boundary, rest[from..i].parse::<f64>()) {
            (true, Ok(n)) => {
                out += &rest[..from];
                out += &format!("{}px", (n * 1600.0).round() / 100.0)
            }
            _ => out += &rest[..i + 3],
        }
        rest = &rest[i + 3..];
    }
    out + rest
}
