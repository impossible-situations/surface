mod alerts;
mod estimate;
mod files;
mod look_again;
mod notes;
mod past;
mod print;
mod profile;

use crate::{
    data::Job,
    models::{Icon, Opens},
};
use surface::{Ask, view::View};

pub struct Around<'a> {
    pub ask: &'a Ask,
    pub path: String,
    pub job: &'a Job,
    pub refusal: &'a str,
}

pub struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub opens: Opens,
    pub applies: fn(&Around<'_>) -> bool,
    pub count: fn(&Around<'_>) -> u32,
    pub draw: fn(&Around<'_>) -> View,
}

pub fn entries(a: &Around<'_>) -> Vec<Entry> {
    [alerts::entry, estimate::entry, notes::entry, past::entry, profile::entry, look_again::entry, print::entry, files::entry]
        .into_iter()
        .map(|entry| entry())
        .filter(|e| (e.applies)(a))
        .collect()
}
