use serde::{Deserialize, Serialize};
use surface::Model;

#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Book {
    pub id: String,
    pub title: String,
    pub author: String,
    pub note: String,
    pub read: bool,
}

#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Shelf {
    pub books: Vec<Book>,
    pub left: u32,
    pub title: String,
    pub author: String,
    pub error: String,
}
