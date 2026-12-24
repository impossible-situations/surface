use std::{path::PathBuf, thread};
use surface::{
    guide::{self, Guide},
    theme::{Offer, Theme},
    view::{Moment, reader::Reader},
};
use surface_kit::{
    BLOCKS, KIT,
    examples::{Given, SCHEMA},
};

fn dirs() -> Vec<PathBuf> {
    vec![KIT.at.into(), BLOCKS.at.into()]
}
fn all() -> Vec<Guide> {
    guide::read(&dirs()).unwrap_or_else(|f| panic!("{}", f[0]))
}
fn reader() -> Reader {
    Reader::new("en-AU", "Australia/Sydney", None, Moment(1_772_600_000))
}
fn offer() -> Offer {
    let modules = [
        "patch",
        "links",
        "forms",
        "commands",
        "shortcuts",
        "ahead",
        "overlay",
        "fill",
        "later",
        "filter",
        "unsaved",
        "upload",
        "guess",
        "draft",
    ];
    Offer { parts: dirs(), modules: modules.map(String::from).into(), ..Offer::default() }
}
fn read(offer: &Offer, source: &str) -> Result<Theme, String> {
    let own = [("theme.json", r#"{"language":1}"#), ("schema.json", SCHEMA), ("example.view.html", source)];
    Theme::read(offer, own.map(|(n, t)| (n.into(), t.into())).into(), "example").map_err(|f| f[0].to_string())
}

#[test]
fn every_component_says_when_to_use_it_and_shows_how() {
    let all = all();
    assert!(all.len() > 40);
    for g in &all {
        for (what, text) in
            [("an about", &g.about), ("a group", &g.group), ("a `when`", &g.when), ("a guide", &g.text), ("an example", &g.example)]
        {
            assert!(!text.is_empty(), "{} has no {what}", g.name)
        }
        for named in g.text.split("`<").skip(1).filter_map(|t| t.split(['>', ' ']).next()).filter(|n| n.starts_with(char::is_uppercase)) {
            assert!(all.iter().any(|g| g.parts.iter().any(|p| p.name == named)), "{}’s guide names <{named}>, and there is none", g.name)
        }
        assert!(g.example.contains(&format!("<{}", g.name)), "{}’s example does not use it", g.name)
    }
}

#[test]
fn every_example_draws() {
    let (given, reader) = (serde_json::to_value(Given::default()).unwrap(), reader());
    for g in all() {
        let t = read(&offer(), &g.example).unwrap_or_else(|e| panic!("{}: {e}", g.name));
        assert!(t.page(&given, &reader).is_ok_and(|h| !h.is_empty()), "{}", g.name)
    }
}

/// People edit these on a public page, where a panic is a lost answer and a stack that runs out is a lost server.
#[test]
fn nothing_half_typed_can_stop_the_server() {
    let nest = |open: &str, close: &str, n: usize| format!("{}x{}", open.repeat(n), close.repeat(n));
    let mut odd = vec![
        nest("<b>", "</b>", 3000),
        nest("<Fold><Fold.Title>x</Fold.Title><Fold.Body>", "</Fold.Body></Fold>", 28),
        format!("{{{}}}", nest("(", ")", 5000)),
        format!("{{{}true}}", "!".repeat(5000)),
        format!("{{{}1}}", "1 + ".repeat(5000)),
        "{99999999999999999999}".into(),
        "<b>é</b é>".into(),
        "<b></b".into(),
        "<".into(),
        "{".into(),
        "é<é é=\"é\">".into(),
    ];
    for g in all().into_iter().filter(|g| ["Dialog", "Picker", "Slider", "Facts"].contains(&g.name.as_str())) {
        let at: Vec<usize> = g.example.char_indices().map(|c| c.0).collect();
        odd.extend(at.iter().step_by(23).map(|i| g.example[..*i].to_string()));
        odd.extend(
            at.iter()
                .step_by(23)
                .map(|i| format!("{}{}", &g.example[..*i], &g.example[at.iter().find(|n| **n > *i + 2).copied().unwrap_or(*i)..])),
        );
    }
    let given = serde_json::to_value(Given::default()).unwrap();
    let each = odd.len().div_ceil(8);
    thread::scope(|s| {
        for some in odd.chunks(each) {
            let (given, offer) = (&given, offer());
            // As much room as a server's own threads have.
            thread::Builder::new()
                .stack_size(2 << 20)
                .spawn_scoped(s, move || {
                    for source in some {
                        if let Ok(t) = read(&offer, source) {
                            let _ = t.page(given, &reader());
                        }
                    }
                })
                .unwrap();
        }
    });
}
