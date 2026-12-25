use crate::models::{Finish, Shape, Stock};

pub struct Lamp {
    pub id: &'static str,
    pub name: &'static str,
    pub shape: Shape,
    pub about: &'static str,
    pub price: i64,
    pub facts: [(&'static str, &'static str); 4],
}
pub const LAMPS: [Lamp; 3] = [
    Lamp {
        id: "canal",
        name: "Canal lamp",
        shape: Shape::Canal,
        about: "A lantern with a carrying handle, for a table that moves outside in summer.",
        price: 14_800,
        facts: [("Light", "2,700 K, dimmable"), ("Power", "Battery, 18 hours"), ("Weight", "1.4 kg"), ("Made of", "Spun steel and glass")],
    },
    Lamp {
        id: "stair",
        name: "Stair lamp",
        shape: Shape::Stair,
        about: "A small dome on a long stem. It lights the step and not the eye.",
        price: 18_200,
        facts: [("Light", "2,200 K, fixed"), ("Power", "Mains, 2 m cord"), ("Weight", "2.1 kg"), ("Made of", "Cast iron and steel")],
    },
    Lamp {
        id: "reading",
        name: "Reading lamp",
        shape: Shape::Reading,
        about: "An arm that stays where it is put, and a shade that turns.",
        price: 21_500,
        facts: [("Light", "3,000 K, dimmable"), ("Power", "Mains, 3 m cord"), ("Weight", "2.8 kg"), ("Made of", "Steel and oak")],
    },
];
pub const FINISHES: [(Finish, &str, &str); 3] =
    [(Finish::Brass, "brass", "Brass"), (Finish::Moss, "moss", "Moss"), (Finish::Ink, "ink", "Ink")];
pub const SIZES: [(&str, &str, i64); 2] = [("table", "Table", 0), ("floor", "Floor", 8_800)];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub lamp: usize,
    pub finish: usize,
    pub size: usize,
}
impl Item {
    pub fn named(lamp: &str, finish: &str, size: &str) -> Option<Item> {
        let or_first = |at: Option<usize>, given: &str| if given.is_empty() { Some(0) } else { at };
        Some(Item {
            lamp: LAMPS.iter().position(|l| l.id == lamp)?,
            finish: or_first(FINISHES.iter().position(|f| f.1 == finish), finish)?,
            size: or_first(SIZES.iter().position(|s| s.0 == size), size)?,
        })
    }
    pub fn from_key(key: &str) -> Option<Item> {
        let mut parts = key.split('.');
        Item::named(parts.next()?, parts.next()?, parts.next()?)
    }
    pub fn key(&self) -> String {
        format!("{}.{}.{}", self.of().id, FINISHES[self.finish].1, SIZES[self.size].0)
    }
    pub fn of(&self) -> &'static Lamp {
        &LAMPS[self.lamp]
    }
    pub fn choice(&self) -> String {
        format!("finish={}&size={}", FINISHES[self.finish].1, SIZES[self.size].0)
    }
    pub fn href(&self) -> String {
        if self.finish == 0 && self.size == 0 {
            format!("/shop/{}", self.of().id)
        } else {
            format!("/shop/{}?{}", self.of().id, self.choice())
        }
    }
    pub fn price(&self) -> i64 {
        self.of().price + SIZES[self.size].2
    }
    pub fn left(&self) -> u32 {
        [[8, 2, 0], [12, 5, 3], [6, 9, 1]][self.lamp][(self.finish + self.size) % 3]
    }
    pub fn stock(&self) -> Stock {
        match self.left() {
            0 => Stock::Out,
            1..=3 => Stock::Low,
            _ => Stock::In,
        }
    }
}
