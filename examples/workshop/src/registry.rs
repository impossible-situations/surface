use crate::{
    data::Job,
    models::{Icon, Opens},
    panels,
};
use surface::{Ask, view::View};

pub struct Around<'a> {
    pub ask: &'a Ask,
    pub path: String,
    pub job: &'a Job,
    pub refusal: &'a str,
}

/// Something that can be opened beside a job. It is drawn only when it is opened.
pub struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub order: u32,
    pub opens: Opens,
    pub applies: fn(&Around<'_>) -> bool,
    pub count: fn(&Around<'_>) -> u32,
    pub draw: fn(&Around<'_>) -> View,
}

pub fn entries(a: &Around<'_>) -> Vec<Entry> {
    let mut all: Vec<Entry> = panels::ALL.iter().map(|e| e()).filter(|e| (e.applies)(a)).collect();
    all.sort_by_key(|e| e.order);
    all
}
