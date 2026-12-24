use serde::{Deserialize, Serialize};
use surface::Model;
use surface::view::{Moment, Money, View};

surface::view::names! { pub enum Icon { Columns3 = "columns-3", MessageSquare = "message-square", LineChart = "line-chart", Rows3 = "rows-3", Cup = "cup", ScrollText = "scroll-text" } }

macro_rules! model { ($($i:item)*) => { $( #[derive(Model, Serialize, Deserialize, Clone, Debug, Default, PartialEq)] #[serde(default)] $i )* } }

model! {
    pub struct Outer {}
    pub struct Link { pub href: String, pub name: String, pub icon: Icon }
    pub struct Person { pub id: String, pub name: String }
    pub struct Sidebar { pub path: String, pub links: Vec<Link>, pub may: String, pub choices: Vec<Person>, pub delay: u32, pub refuse: u32, pub others: u32 }

    pub struct Column { pub id: String, pub name: String, pub cards: View }
    pub struct BoardPage { pub me: String, pub at: String, pub here: String, pub edits: bool, pub mine: View, pub columns: Vec<Column> }
    pub struct Card { pub id: String, pub title: String, pub who: String, pub cost: String, pub edits: bool, pub starred: bool, pub others: u32, pub before: String, pub after: String, pub version: u32 }

    pub struct ThreadPage { pub me: String, pub at: String, pub lines: View, pub mine: View }
    pub struct Line { pub id: String, pub who: String, pub words: String, pub mine: bool, pub version: u32 }

    pub struct DeskPage { pub me: String, pub at: String, pub worth: Money, pub cells: View }
    pub struct Cell { pub id: u32, pub name: String, pub price: Money, pub way: String, pub version: u32 }

    pub struct TablePage { pub me: String, pub count: u32, pub rows: String, pub whole: bool, pub list: View }
    pub struct Row { pub id: String, pub label: String, pub version: u32 }
    pub struct Choice { pub value: String, pub label: String, pub on: bool }
    pub struct ChipLink { pub href: String, pub words: String }
    pub struct LedgerPage { pub me: String, pub totals: String, pub expected: Vec<String>, pub from: String, pub to: String, pub today: String, pub refusal: String, pub kinds: Vec<Choice>, pub narrowed: u32, pub chips: Vec<ChipLink>, pub entries: View, pub next: View }
    pub struct Entry { pub id: String, pub at: Moment, pub kind: String, pub words: String, pub sum: Money }
    /// `after` is the last entry shown, and is empty at the end of the list. A list that has grown long goes on as a page of its own.
    pub struct Next { pub after: String, pub href: String, pub from: String }
    pub struct Sum { pub kind: String, pub count: u32, pub sum: Money }
    pub struct Totals { pub count: u32, pub sums: Vec<Sum>, pub all: Money }
    pub struct SheetLine { pub id: String, pub label: String }
    pub struct Sheet { pub picked: String, pub lines: Vec<SheetLine> }
    pub struct SheetPage { pub me: String, pub sheet: Sheet }

    pub struct Good { pub id: String, pub name: String, pub left: u32 }
    pub struct Goods { pub rows: Vec<Good> }
    pub struct Move { pub id: String, pub who: String, pub words: String, pub at: Moment }
    pub struct Moves { pub rows: Vec<Move> }
    pub struct StockPage { pub me: String, pub goods: View, pub picked: View, pub moves: View }

    pub struct ShopPage { pub at: String, pub id: String, pub other: String, pub name: String, pub about: String, pub price: Money, pub stock: String }
    pub struct BagLine { pub id: String, pub name: String, pub many: u32, pub sum: Money }
    pub struct Yours { pub at: String, pub hello: String, pub refusal: String, pub lines: Vec<BagLine>, pub total: Money }
}
