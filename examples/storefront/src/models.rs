use surface::{
    choice, model,
    view::{Moment, Money, View},
};

surface::view::names! { pub enum Shape { Canal = "lamp-canal", Stair = "lamp-stair", Reading = "lamp-reading" } }

choice! {
    pub enum Finish { #[default] Brass, Moss, Ink }
    pub enum Stock { #[default] In, Low, Out }
}

model! {
    pub struct Outer {}
    pub struct Top {}
    pub struct Missing {}
    pub struct Fact { pub name: String, pub value: String }
    pub struct Card { pub href: String, pub name: String, pub shape: Shape, pub finish: Finish, pub from: Money }
    pub struct Shelf { pub lamps: Vec<Card> }
    pub struct Pick { pub href: String, pub label: String, pub finish: Finish, pub on: bool }
    pub struct Product {
        pub id: String, pub name: String, pub about: String, pub shape: Shape, pub finish: Finish, pub size: String,
        pub price: Money, pub stock: Stock, pub finishes: Vec<Pick>, pub sizes: Vec<Pick>, pub facts: Vec<Fact>,
        pub yours: String, pub others: Vec<Card>,
    }

    pub struct Yours { pub who: String, pub count: u32 }
    pub struct YourPrice { pub price: Money, pub trade: bool }

    pub struct Line { pub key: String, pub name: String, pub detail: String, pub href: String, pub shape: Shape, pub finish: Finish, pub many: u32, pub sum: Money }
    pub struct Bag { pub id: String, pub lines: Vec<Line>, pub refusal: String, pub trade: bool, pub off: Money, pub total: Money }
    pub struct BagPage { pub bag: View }

    pub struct Persona { pub id: String, pub name: String, pub about: String }
    pub struct Order { pub number: String, pub at: Moment, pub count: u32, pub total: Money }
    pub struct Account { pub id: String, pub why: String, pub then: String, pub name: String, pub about: String, pub orders: Vec<Order>, pub people: Vec<Persona> }
    pub struct AccountPage { pub account: View }
}
