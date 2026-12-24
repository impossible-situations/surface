use crate::{models::*, registry::Entry};

pub fn entry() -> Entry {
    Entry {
        id: "profile",
        label: "In the register",
        icon: Icon::FileText,
        order: 4,
        opens: Opens::Panel,
        applies: |_| true,
        count: |_| 0,
        draw: |a| {
            let p = &a.job.piece;
            a.ask.view(
                "profile",
                &Profile {
                    facts: [("Name", &p.name), ("Made", &p.made), ("Lender", &p.lender), ("Number", &p.number), ("Kept in", &p.kept)]
                        .map(|(l, v)| Fact { label: l.into(), value: v.clone() })
                        .into(),
                },
            )
        },
    }
}
