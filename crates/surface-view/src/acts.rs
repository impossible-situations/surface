fn bare(t: &str) -> Vec<char> {
    let c: Vec<char> = t.chars().collect();
    let (mut out, mut i, mut last) = (c.clone(), 0, ' ');
    let skip = |mut i: usize, end: char| {
        let mut set = false;
        while i < c.len() && (c[i] != end || set) {
            match c[i] {
                '\\' => i += 1,
                '[' if end == '/' => set = true,
                ']' => set = false,
                _ => {}
            }
            i += 1
        }
        i + 1
    };
    while i < c.len() {
        let from = i;
        let word = || out[..from].iter().rev().skip_while(|c| c.is_whitespace()).take_while(|c| c.is_alphanumeric()).collect::<String>();
        i = match (c[i], c.get(i + 1)) {
            ('/', Some('/')) => c[i..].iter().position(|x| *x == '\n').map_or(c.len(), |n| i + n),
            ('/', Some('*')) => (i + 2..c.len()).find(|n| c[*n] == '*' && c.get(n + 1) == Some(&'/')).map_or(c.len(), |n| n + 2),
            ('/', _) if "(,=:[!&|?{};+> ".contains(last) || word() == "nruter" => skip(i + 1, '/'),
            ('"' | '\'', _) => skip(i + 1, c[i]),
            ('`', _) => template(&c, i + 1),
            (x, _) => {
                if !x.is_whitespace() {
                    last = x
                }
                i += 1;
                continue;
            }
        }
        .min(c.len());
        let comment = c[from] == '/' && matches!(c.get(from + 1), Some('/' | '*'));
        out[from..i].fill(if comment { ' ' } else { '"' });
        if !comment {
            last = '"'
        }
    }
    out
}
fn template(c: &[char], mut i: usize) -> usize {
    while i < c.len() && c[i] != '`' {
        match (c[i], c.get(i + 1)) {
            ('\\', _) => i += 1,
            ('$', Some('{')) => {
                let mut deep = 0;
                i += 1;
                while i < c.len() {
                    match (c[i], c.get(i + 1)) {
                        ('/', Some('/')) => i = c[i..].iter().position(|x| *x == '\n').map_or(c.len(), |n| i + n),
                        ('/', Some('*')) => {
                            i = (i + 2..c.len()).find(|n| c[*n] == '*' && c.get(n + 1) == Some(&'/')).map_or(c.len(), |n| n + 1)
                        }
                        (q @ ('"' | '\''), _) => {
                            i += 1;
                            while i < c.len() && c[i] != q {
                                if c[i] == '\\' {
                                    i += 1;
                                }
                                i += 1;
                            }
                        }
                        ('{', _) => deep += 1,
                        ('}', _) => {
                            deep -= 1;
                            if deep == 0 {
                                break;
                            }
                        }
                        ('`', _) => i = template(c, i + 1).saturating_sub(1),
                        _ => {}
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    i + 1
}

fn inside(c: &[char], open: usize) -> (Vec<usize>, usize) {
    let (mut deep, mut out) = (0, vec![]);
    for (i, x) in c.iter().enumerate().skip(open) {
        if matches!(x, ')' | ']' | '}') {
            deep -= 1;
            if deep == 0 {
                return (out, i);
            }
        }
        if deep == 1 && !x.is_whitespace() {
            out.push(i)
        }
        if matches!(x, '(' | '[' | '{') {
            deep += 1
        }
    }
    (out, c.len())
}
fn next(c: &[char], i: usize) -> usize {
    (i..c.len()).find(|n| !c[*n].is_whitespace()).unwrap_or(c.len())
}
fn word(c: &[char], i: usize) -> String {
    c[i..].iter().take_while(|x| x.is_alphanumeric() || matches!(x, '_' | '$')).collect()
}

fn names(whole: &[char], c: &[char], open: usize) -> Option<Vec<String>> {
    let (top, end) = inside(c, open);
    let (mut out, mut at) = (vec![], next(c, open + 1));
    while at < end {
        let mut name = word(c, at);
        if name == "async" && !matches!(c.get(next(c, at + 5)), Some('(' | ':' | ',' | '}') | None) {
            at = next(c, at + 5);
            name = word(c, at)
        }
        if c.get(at) == Some(&'"') {
            let delim = whole.get(at).copied().unwrap_or('"');
            name = whole[at + 1..].iter().take_while(|x| **x != delim).collect()
        }
        if name.is_empty() {
            return None;
        }
        out.push(name);
        at = top.iter().find(|i| **i > at && c[**i] == ',').map_or(end, |i| next(c, i + 1));
    }
    Some(out)
}

pub(crate) fn of(script: &str) -> Option<Vec<String>> {
    let whole: Vec<char> = script.chars().collect();
    let c = bare(script);
    let call: Vec<char> = "island(\"".chars().collect();
    let open = c.windows(call.len()).position(|w| w == call)? + call.len() - 2;
    let (top, _) = inside(&c, open);
    let body = next(&c, top.windows(2).find(|w| c[w[0]] == '=' && c[w[1]] == '>' && w[1] == w[0] + 1)?[1] + 1);
    match c.get(body)? {
        '(' => {
            let at = next(&c, body + 1);
            if c.get(at) == Some(&'{') { names(&whole, &c, at) } else { None }
        }
        '{' => {
            let (top, _) = inside(&c, body);
            let starts = top
                .iter()
                .filter(|i| word(&c, **i) == "return" && **i > 0 && !(c[**i - 1].is_alphanumeric() || matches!(c[**i - 1], '_' | '$')))
                .map(|i| next(&c, i + 6));
            let all = starts
                .map(|at| match c.get(at) {
                    Some('{') => names(&whole, &c, at),
                    Some(';') => Some(vec![]),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(all.concat())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::of;
    fn is(script: &str, acts: &[&str]) {
        assert_eq!(of(script), Some(acts.iter().map(|a| a.to_string()).collect()), "{script}")
    }

    #[test]
    fn every_way_of_writing_an_action_is_read() {
        is("island(\"a-b\", (host) => ({\n  show() {\n    if (host) { hide({ no: 1 }) }\n  },\n}));", &["show"]);
        is(
            "island(\"a-b\", (host, parts: Parts) => {\n  const say = () => { return { not: 1 }; };\n  return { show: () => {}, async copy(event) {}, async: 1, hide, 'put': say, last: async (a, b) => a };\n});",
            &["show", "copy", "async", "hide", "put", "last"],
        );
        is("island(\"a-b\", () => {\n  return {};\n});", &[]);
        is("island(\"a-b\", () => {\n  start();\n});", &[]);
        is("island(\"a-b\", (host) => {\n  if (!host) return {};\n  return { go() {} };\n});", &["go"]);
    }
    #[test]
    fn brackets_in_text_do_not_count() {
        is(
            "// island(\"x\", { \nisland(\"a-b\", () => {\n  const a = \"}\", b = `{${[1].map((n) => `}${n}`)}`, c = /[/}]\\/{/g.test('}'), d = 4 / 2 / 1; /* } */\n  return { go() { return \"}\" }, stop() {} };\n});",
            &["go", "stop"],
        );
    }
    #[test]
    fn what_cannot_be_told_is_not_guessed_at() {
        for s in [
            "island(\"a-b\", start);",
            "island(\"a-b\", (h) => menu(h));",
            "island(\"a-b\", (h) => ({ ...menu(h), go() {} }));",
            "island(\"a-b\", () => {\n  const acts = {};\n  return acts;\n});",
            "island(\"a-b\", () => ({ [name]() {} }));",
        ] {
            assert_eq!(of(s), None, "{s}")
        }
    }
}
