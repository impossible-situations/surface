use crate::{models::*, registry::Entry};

pub fn entry() -> Entry {
    Entry {
        id: "past",
        label: "Past treatments",
        icon: Icon::Archive,
        order: 3,
        opens: Opens::Panel,
        applies: |a| !a.job.past.is_empty(),
        count: |_| 0,
        draw: |a| a.ask.view("past", &Past { rows: a.job.past.clone() }),
    }
}
