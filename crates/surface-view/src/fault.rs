#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}
impl Pos {
    pub const START: Pos = Pos { line: 1, col: 1 };
    #[cfg(feature = "check")]
    pub(crate) fn at(text: &str, i: usize) -> Pos {
        let before = &text[..i];
        Pos { line: before.matches('\n').count() + 1, col: before.chars().rev().take_while(|c| *c != '\n').count() + 1 }
    }
}

#[derive(Debug, Clone)]
pub struct Fault {
    pub file: String,
    pub pos: Pos,
    pub text: String,
    pub help: Option<String>,
    pub code: &'static str,
}
impl Fault {
    pub fn new(file: &str, pos: Pos, code: &'static str, text: String, help: Option<String>) -> Fault {
        Fault { file: file.into(), pos, text, help, code }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}:{} {} {}", self.file, self.pos.line, self.pos.col, self.code, self.text)?;
        if let Some(h) = &self.help {
            write!(f, "\n  help: {h}")?;
        }
        Ok(())
    }
}
impl std::error::Error for Fault {}

pub fn near<S: AsRef<str>>(want: &str, have: impl IntoIterator<Item = S>) -> Option<String> {
    have.into_iter()
        .map(|h| (dist(want, h.as_ref()), h.as_ref().to_string()))
        .filter(|(d, h)| *d <= 1 + h.len() / 3)
        .min_by_key(|(d, _)| *d)
        .map(|x| x.1)
}
pub fn hint(want: &str, have: impl IntoIterator<Item = impl AsRef<str>>) -> Option<String> {
    near(want, have).map(|h| format!("did you mean `{h}`?"))
}

fn dist(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = prev + (x != *y) as usize;
            prev = row[j + 1];
            row[j + 1] = cost.min(row[j] + 1).min(prev + 1);
        }
    }
    row[b.len()]
}
