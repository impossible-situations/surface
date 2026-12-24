use serde::{Deserialize, Serialize};
use surface::Model;

#[derive(Model, Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Span {
    pub text: String,
    pub code: bool,
    pub href: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Point {
    pub words: Vec<Span>,
}
#[derive(Model, Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Block {
    pub title: String,
    pub words: Vec<Span>,
    pub points: Vec<Point>,
    pub steps: Vec<Point>,
    pub name: String,
    pub code: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Prose {
    pub blocks: Vec<Block>,
}

pub fn read(text: &str, link: &dyn Fn(&str) -> String) -> Prose {
    let mut blocks: Vec<Block> = vec![];
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let number = line.split_once(". ").filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let last = blocks.last_mut();
        if line.starts_with("```") {
            let code: Vec<&str> = lines.by_ref().take_while(|l| !l.starts_with("```")).collect();
            let name = line.split_once(' ').map_or("Example", |l| l.1);
            blocks.push(Block { name: name.into(), code: code.join("\n"), ..Default::default() })
        } else if let Some(title) = line.strip_prefix("## ") {
            blocks.push(Block { title: title.into(), ..Default::default() })
        } else if let Some(point) = line.strip_prefix("- ") {
            let point = Point { words: spans(point, link) };
            match last {
                Some(b) if !b.points.is_empty() => b.points.push(point),
                _ => blocks.push(Block { points: vec![point], ..Default::default() }),
            }
        } else if let Some((_, step)) = number {
            let step = Point { words: spans(step, link) };
            match last {
                Some(b) if !b.steps.is_empty() => b.steps.push(step),
                _ => blocks.push(Block { steps: vec![step], ..Default::default() }),
            }
        } else if !line.trim().is_empty() {
            blocks.push(Block { words: spans(line, link), ..Default::default() })
        }
    }
    Prose { blocks }
}

fn spans(line: &str, link: &dyn Fn(&str) -> String) -> Vec<Span> {
    line.split('`')
        .enumerate()
        .filter(|(_, t)| !t.is_empty())
        .map(|(i, t)| {
            let code = i % 2 == 1;
            Span { text: t.into(), code, href: if code { link(t) } else { String::new() } }
        })
        .collect()
}
