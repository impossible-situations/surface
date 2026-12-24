use crate::{
    engine,
    models::*,
    registry::{Around, Entry},
};

pub fn entry() -> Entry {
    Entry {
        id: "alerts",
        label: "Alerts",
        icon: Icon::TriangleAlert,
        order: 0,
        opens: Opens::Panel,
        applies: |_| true,
        count: |a| all(a).iter().filter(|x| !x.seen).count() as u32,
        draw: |a| a.ask.view("alerts", &Alerts { path: a.path.clone(), alerts: all(a) }),
    }
}

fn all(a: &Around<'_>) -> Vec<AlertView> {
    let (e, c) = (a.job, &a.job.piece);
    let lacks = |id: &str, title: &str, words: &str| AlertView {
        id: id.into(),
        level: Level::Warning,
        title: title.into(),
        words: words.into(),
        fix: format!("{}/tools/missing-{id}", a.path),
        ..Default::default()
    };
    let mut out = vec![];
    if c.number.is_empty() {
        out.push(lacks("number", "No register number", "A piece cannot leave the building without one."))
    }
    if c.kept.is_empty() {
        out.push(lacks("kept", "Nowhere to put it back", "Say where it is kept when it is not here."))
    }
    for f in e.forms() {
        out.extend(f.alerts().map(|x| AlertView {
            level: match x.level {
                engine::Level::Info => Level::Info,
                engine::Level::Warning => Level::Warning,
                engine::Level::Critical => Level::Critical,
            },
            title: x.title.clone(),
            words: x.words.clone(),
            ask: x.ask,
            seen: e.seen.contains(&x.id),
            id: x.id.clone(),
            ..Default::default()
        }));
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.level as u8));
    out
}
