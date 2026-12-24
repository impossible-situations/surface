use serde::{Deserialize, Serialize};
use surface::{
    Model,
    view::{Moment, Money, View},
};

surface::view::names! { pub enum Icon { TriangleAlert = "triangle-alert", Calculator = "calculator", Paperclip = "paperclip", CalendarPlus = "calendar-plus", NotebookPen = "notebook-pen", Printer = "printer", FileText = "file-text", Archive = "archive" } }

macro_rules! model { ($($i:item)*) => { $( #[derive(Model, Serialize, Deserialize, Clone, Debug, Default, PartialEq)] #[serde(default)] $i )* } }
macro_rules! choice { ($($i:item)*) => { $( #[derive(Model, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)] #[serde(rename_all = "snake_case")] $i )* } }

choice! {
    pub enum Kind { #[default] Line, Area, Pick, One, Many, Tick, Worked, Sign }
    pub enum Input { #[default] Text, Number, Date }
    pub enum Standing { #[default] Empty, Started, Done, Wrong }
    pub enum Opens { #[default] Panel, Dialog, Menu }
    pub enum Level { #[default] Info, Warning, Critical }
}
model! {
    pub struct Outer {}
    pub struct BenchRow { pub id: String, pub name: String, pub number: String, pub started: bool, pub done: bool }
    pub struct Bench { pub rows: Vec<BenchRow> }


    pub struct Choice { pub value: String, pub label: String, pub on: bool }
    pub struct Question { pub id: String, pub name: String, pub kind: Kind, pub input: Input, pub label: String, pub hint: String, pub required: bool, pub value: String, pub error: String, pub min: String, pub max: String, pub step: String, pub choices: Vec<Choice> }
    pub struct Row { pub id: String, pub key: String, pub heading: String, pub spare: bool, pub questions: Vec<Question> }
    pub struct Section { pub id: String, pub name: String, pub label: String, pub state: Standing, pub filled: u32, pub total: u32, pub missing: u32, pub many: bool, pub room: bool, pub add: String, pub rows: Vec<Row> }
    pub struct FormView { pub id: String, pub title: String, pub filled: u32, pub total: u32, pub ready: bool, pub submitted: bool, pub locked: bool, pub at: Moment, pub sections: Vec<Section> }
    pub struct Tool { pub id: String, pub label: String, pub icon: Icon, pub opens: Opens, pub count: u32, pub on: bool }
    pub struct JobPage { pub path: String, pub query: String, pub name: String, pub made: String, pub lender: String, pub dirty: bool, pub ready: bool, pub done: bool, pub amending: bool, pub wrong: u32, pub first_wrong: String, pub forms: Vec<FormView>, pub panel: String, pub panel_title: String, pub panel_body: View, pub tools: Vec<Tool> }

    pub struct AlertView { pub id: String, pub level: Level, pub title: String, pub words: String, pub fix: String, pub ask: bool, pub seen: bool }
    pub struct Alerts { pub path: String, pub alerts: Vec<AlertView> }
    pub struct Check { pub words: String, pub ok: bool }
    pub struct Estimate { pub name: String, pub cost: Money, pub checks: Vec<Check> }
    pub struct Treated { pub id: String, pub what: String, pub at: Moment, pub by: String }
    pub struct Past { pub rows: Vec<Treated> }
    pub struct LookAgain { pub path: String, pub on: String, pub refusal: String }
    pub struct Note { pub id: String, pub words: String, pub by: String, pub at: Moment }
    pub struct Notes { pub path: String, pub typed: String, pub refusal: String, pub notes: Vec<Note> }
    pub struct Fact { pub label: String, pub value: String }
    pub struct Profile { pub facts: Vec<Fact> }
    pub struct FileRow { pub id: String, pub name: String, pub size: String, pub at: Moment }
    pub struct Files { pub path: String, pub files: Vec<FileRow>, pub refusal: String }
    pub struct Paper { pub href: String, pub name: String }
    pub struct Print { pub papers: Vec<Paper> }
    pub struct Missing { pub path: String, pub who: String, pub field: String, pub label: String, pub typed: String, pub refusal: String }
}
