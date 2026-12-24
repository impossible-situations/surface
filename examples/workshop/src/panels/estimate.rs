use crate::{models::*, registry::Entry};
use surface::view::Money;

pub fn entry() -> Entry {
    Entry {
        id: "estimate",
        label: "Estimate",
        icon: Icon::Calculator,
        order: 1,
        opens: Opens::Panel,
        applies: |a| a.job.form("treatment").is_some(),
        count: |_| 0,
        draw: |a| {
            let f = a.job.form("treatment").unwrap();
            let textile = f.get("kind") == "textile";
            let check = |words: &str, ok| Check { words: words.into(), ok };
            a.ask.view(
                "estimate",
                &Estimate {
                    name: if textile { "a textile" } else { "an object" }.into(),
                    cost: Money { minor: if textile { 48000 } else { 32500 }, currency: "AUD".into() },
                    checks: vec![
                        check("In the register", !a.job.piece.number.is_empty()),
                        check("Photographed", f.get("photographed") == "yes"),
                        check("Declaration made", f.get("declared") == "yes"),
                    ],
                },
            )
        },
    }
}
