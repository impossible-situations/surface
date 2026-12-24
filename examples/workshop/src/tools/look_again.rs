use crate::{models::*, tools::Entry};

pub fn entry() -> Entry {
    Entry {
        id: "look-again",
        label: "Look again",
        icon: Icon::CalendarPlus,
        opens: Opens::Dialog,
        applies: |_| true,
        count: |_| 0,
        draw: |a| {
            a.ask.view(
                "look-again",
                &LookAgain {
                    path: a.path.clone(),
                    on: a.job.form("treatment").map(|f| f.get("look_again")).unwrap_or_default(),
                    ..Default::default()
                },
            )
        },
    }
}
