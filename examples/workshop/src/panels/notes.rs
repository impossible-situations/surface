use crate::{models::*, registry::Entry};

pub fn entry() -> Entry {
    Entry {
        id: "notes",
        label: "Notes",
        icon: Icon::NotebookPen,
        order: 2,
        opens: Opens::Panel,
        applies: |_| true,
        count: |a| a.job.notes.len() as u32,
        draw: |a| a.ask.view("notes", &Notes { path: a.path.clone(), notes: a.job.notes.clone(), ..Default::default() }),
    }
}
