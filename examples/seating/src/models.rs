use surface::{choice, model, view::View};

choice! {
    pub enum Held { #[default] Free, Mine, Taken }
}

model! {
    pub struct Outer {}
    pub struct Table { pub id: String, pub name: String, pub seats: View, pub pointers: View }
    pub struct Plan { pub at: String, pub me: String, pub here: View, pub tables: Vec<Table> }
    pub struct Seat {
        pub id: String, pub place: String, pub version: u32, pub label: String, pub held: Held,
        pub who: String, pub short: String, pub tint: String, pub mine: View,
    }
    pub struct Face { pub id: String, pub name: String, pub short: String, pub tint: String, pub doing: String, pub away: bool, pub program: bool }
    pub struct Here { pub count: u32, pub free: u32, pub faces: Vec<Face> }
    pub struct Pointer { pub id: String, pub name: String, pub tint: String, pub x: u32, pub y: u32 }
}
