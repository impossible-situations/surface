use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const COLUMNS: [(&str, &str); 3] = [("todo", "To do"), ("doing", "Doing"), ("done", "Done")];
pub const GOODS: [(&str, &str, &str, i64); 2] =
    [("mug", "Tide mug", "Holds 350 ml, and keeps it warm.", 4200), ("bowl", "Low bowl", "For soup, or keys.", 5600)];

#[derive(Clone)]
pub struct Card {
    pub id: u32,
    pub title: String,
    pub who: String,
    pub cost: i64,
    pub stars: BTreeSet<String>,
    pub version: u32,
}
#[derive(Clone)]
pub struct Line {
    pub id: u32,
    pub who: String,
    pub words: String,
    pub version: u32,
}
#[derive(Clone, Copy)]
pub struct Cell {
    pub price: i64,
    pub up: bool,
    pub version: u32,
}
#[derive(Clone)]
pub struct Row {
    pub id: u32,
    pub label: String,
    pub version: u32,
}

#[derive(Default)]
pub struct World {
    pub columns: [Vec<Card>; 3],
    pub lines: Vec<Line>,
    pub cells: Vec<Cell>,
    pub rows: Vec<Row>,
    pub stock: BTreeMap<&'static str, u32>,
    pub bags: HashMap<String, BTreeMap<String, u32>>,
    pub here: BTreeMap<String, u32>,
    pub done: HashMap<String, bool>,
    pub delay: u32,
    pub refuse: u32,
    pub others: u32,
    pub asked: u32,
    pub last: u32,
}

impl World {
    pub fn new() -> World {
        let mut w = World { last: 1000, ..Default::default() };
        let titles = [
            "Check the fridge log",
            "Reply to the landlord",
            "Order labels",
            "Fix the slow till",
            "Book the electrician",
            "Count the safe",
            "Train the new starter",
            "Update the roster",
        ];
        for i in 0..60 {
            let id = w.next();
            w.columns[i % 3].push(Card {
                id,
                title: format!("{} {}", titles[i % 8], i + 1),
                who: ["ada", "bo", "cy"][i % 3].into(),
                cost: 5000 + 1700 * i as i64,
                stars: BTreeSet::new(),
                version: 1,
            });
        }
        for i in 0..80 {
            let id = w.next();
            w.lines.push(Line {
                id,
                who: ["ada", "bo", "cy"][i % 3].into(),
                words: format!("{}, number {}", titles[i % 8], i + 1),
                version: 1,
            })
        }
        w.cells = (0..240).map(|i| Cell { price: 1000 + 37 * i, up: true, version: 1 }).collect();
        w.stock = GOODS.iter().map(|g| (g.0, 40)).collect();
        w
    }
    pub fn next(&mut self) -> u32 {
        self.last += 1;
        self.last
    }
    pub fn fill(&mut self, n: usize) {
        self.rows.clear();
        self.more(n)
    }
    pub fn more(&mut self, n: usize) {
        for _ in 0..n {
            let id = self.next();
            self.rows.push(Row { id, label: format!("row {id}"), version: 1 })
        }
    }

    pub fn card(&self, id: u32) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().find_map(|(c, l)| l.iter().position(|x| x.id == id).map(|i| (c, i)))
    }
    pub fn shift(&mut self, id: u32, to: Option<usize>) -> bool {
        let Some((c, i)) = self.card(id) else { return false };
        let mut card = self.columns[c].remove(i);
        card.version += 1;
        if let Some(to) = to {
            self.columns[to].insert(0, card)
        }
        true
    }
    pub fn refuses(&mut self) -> bool {
        self.asked += 1;
        self.refuse > 0 && self.asked.is_multiple_of(self.refuse)
    }
}
