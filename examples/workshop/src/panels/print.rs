use crate::{models::*, registry::Entry};

pub fn entry() -> Entry {
    Entry {
        id: "print",
        label: "Print",
        icon: Icon::Printer,
        order: 6,
        opens: Opens::Menu,
        applies: |_| true,
        count: |_| 0,
        draw: |a| {
            let paper = |id: &str, name: &str| Paper { href: format!("{}/print/{id}", a.path), name: name.into() };
            let mut papers = vec![paper("plan", "Treatment plan"), paper("label", "Box label")];
            if a.job.form("treatment").is_some_and(|f| f.get("kind") == "textile") {
                papers.push(paper("textile", "Textile care sheet"))
            }
            a.ask.view("print", &Print { papers })
        },
    }
}
