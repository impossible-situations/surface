//! The kit, a page for each component. Everything a page says is read from the guide beside the component.
use crate::{home::weight, words};
use axum::{
    Router,
    body::Bytes,
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::LazyLock, time::Instant};
use surface::{
    App, Ask, At, Model, Upload,
    guide::{self, Guide},
    http::Document,
    page, take,
    theme::Theme,
    view::{Fault, Pos, View},
};
use surface_kit::{
    BLOCKS, KIT,
    examples::{Given, SCHEMA},
};

macro_rules! model { ($($i:item)*) => { $( #[derive(Model, Serialize, Deserialize, Clone, Default)] #[serde(default)] $i )* } }
model! {
    pub struct Item { pub name: String, pub stem: String, pub when: String, pub here: bool }
    pub struct Group { pub name: String, pub items: Vec<Item> }
    pub struct Wrong { pub at: u32, pub text: String, pub help: String }
    pub struct Tried { pub shown: View, pub wrong: Vec<Wrong>, pub more: u32, pub made: String }
    pub struct KitPage { pub count: u32, pub groups: Vec<Group>, pub source: String, pub tried: Tried }
    pub struct Param { pub name: String, pub takes: String, pub unset: String }
    pub struct Part { pub name: String, pub about: String, pub required: bool, pub params: Vec<Param> }
    pub struct ComponentPage { pub name: String, pub stem: String, pub about: String, pub when: String, pub block: bool, pub script: String, pub fills: bool, pub source: String, pub tried: Tried, pub guide: View, pub parts: Vec<Part>, pub groups: Vec<Group> }
    pub struct OwnPage { pub guide: View }
    pub struct ClassesPage {}
    pub struct Draft { pub source: String, pub back: String }
    pub struct Markup { pub source: String }

    pub struct Person { pub id: String, pub name: String, pub about: String }
    pub struct People { pub people: Vec<Person> }
    pub struct Places { pub places: Vec<Item> }
    pub struct Loan { pub id: u32, pub title: String }
    pub struct Rest { pub from: String, pub last: u32 }
    pub struct Said { pub words: String }
    pub struct Totals { pub loans: u32, pub late: u32 }
}

const GROUPS: [&str; 7] = ["Buttons and menus", "Fields", "Choices", "Over the page", "Lists and records", "Status and messages", "Layout"];
const SKILL: &str = include_str!("../../crates/cargo-surface/skill/kit/SKILL.md");
const MIXED: &str = include_str!("../kit/app/pages/components/mixed-example.view.html");
const MOST: usize = 12_000;
const SHOWN: usize = 4;

static ALL: LazyLock<Vec<Guide>> = LazyLock::new(|| {
    let dirs = [KIT.at, BLOCKS.at].map(PathBuf::from);
    guide::read(&dirs).unwrap_or_else(|f| panic!("{}", f[0]))
});

fn groups(here: &str) -> Vec<Group> {
    GROUPS
        .iter()
        .map(|name| Group {
            name: name.to_string(),
            items: ALL
                .iter()
                .filter(|g| g.group == *name)
                .map(|g| Item { name: g.name.clone(), stem: g.stem.clone(), when: g.when.clone(), here: g.stem == here })
                .collect(),
        })
        .collect()
}
/// The page about a component that is named in code, as `<Dialog>` or `<Dialog.Title>`.
fn link(code: &str) -> String {
    let tag = code.strip_prefix('<').and_then(|t| t.split(['>', ' ']).next()).unwrap_or_default();
    ALL.iter().find(|g| g.parts.iter().any(|p| p.name == tag)).map_or(String::new(), |g| format!("/kit/{}", g.stem))
}
fn prose(ask: &Ask, text: &str) -> View {
    ask.view("prose", &words::read(text, &link))
}

fn tried(ask: &Ask, source: &str) -> Tried {
    let began = Instant::now();
    let wrong = |text: &str, help: &str| vec![Fault::new("", Pos::START, "size", text.into(), Some(help.into()))];
    let made = if source.len() > MOST {
        Err(wrong("this is longer than an example can be", "take some of it out"))
    } else {
        let own = [("theme.json", "{\"language\":1}"), ("schema.json", SCHEMA), ("example.view.html", source)];
        Theme::read(&ask.surface.offer(), own.map(|(n, t)| (n.into(), t.into())).into(), "example").and_then(|t| {
            let given = serde_json::to_value(Given::default()).expect("it is plain data");
            t.view(&given, &ask.surface.anyone()).map_err(|_| wrong("this takes too much work to draw", "take some of it out"))
        })
    };
    match made {
        Ok(shown) => Tried { shown, made: format!("{:.0} ms", (began.elapsed().as_secs_f64() * 1e3).max(1.0)), ..Tried::default() },
        Err(all) => Tried {
            more: all.len().saturating_sub(SHOWN) as u32,
            wrong: all
                .into_iter()
                .take(SHOWN)
                .map(|f| Wrong { at: f.pos.line as u32, text: f.text, help: f.help.unwrap_or_default() })
                .collect(),
            ..Tried::default()
        },
    }
}

/// An example that was checked as the site was built, so only what a visitor writes is checked while they wait.
fn ready(ask: &Ask, name: &str) -> Tried {
    Tried { shown: ask.view(name, &Given::default()), ..Tried::default() }
}

fn named(title: &str, about: &str) -> Document {
    Document {
        title: format!("{title} · Surface"),
        shared: true,
        meta: vec![("description", about.into()), ("color-scheme", "light dark".into())],
        ..Document::default()
    }
}

fn answer(ask: &Ask, d: Draft, first: &str) -> Response {
    let back = !d.back.is_empty();
    let source = if back { first.into() } else { d.source };
    let made = ask.answer().region("tried", &ask.view("try-answer", &tried(ask, &source)));
    if back { made.region("markup", &ask.view("try-markup", &Markup { source })).send() } else { made.send() }
}

fn kit(ask: &Ask, source: Option<String>) -> Response {
    if ask.wants_markdown() {
        return ask.markdown(index());
    }
    let shared = source.is_none();
    let tried = source.as_ref().map_or_else(|| ready(ask, "mixed-example"), |s| tried(ask, s));
    let source = source.unwrap_or(MIXED.trim_end().into());
    let shown = KitPage { count: ALL.len() as u32, groups: groups(""), tried, source };
    let d = named("Kit", "Every component in the kit: what it is for, what it takes and an example to change.");
    ask.page(&[("main", ask.view("components", &shown))], Document { shared, ..d })
}

fn one(ask: &Ask, stem: &str, source: Option<String>) -> Response {
    let Some(g) = ALL.iter().find(|g| g.stem == stem) else { return StatusCode::NOT_FOUND.into_response() };
    if ask.wants_markdown() {
        return ask.markdown(g.markdown());
    }
    let shared = source.is_none();
    let tried = match &source {
        _ if g.fills => Tried::default(),
        Some(s) => tried(ask, s),
        None => ready(ask, &format!("{stem}-example")),
    };
    let shown = ComponentPage {
        name: g.name.clone(),
        stem: stem.into(),
        about: g.about.clone(),
        when: g.when.clone(),
        block: std::path::Path::new(BLOCKS.at).join(stem).is_dir(),
        script: g.scripts.iter().map(|s| weight(&format!("{s}.js"))).collect::<Vec<_>>().join(" and "),
        fills: g.fills,
        source: source.unwrap_or(g.example.clone()),
        tried,
        guide: prose(ask, &g.text),
        parts: g
            .parts
            .iter()
            .map(|p| Part {
                name: p.name.clone(),
                about: guide::sentence(&p.about),
                required: p.required,
                params: p.params.iter().map(|x| Param { name: x.name.clone(), takes: x.takes.clone(), unset: x.unset.clone() }).collect(),
            })
            .collect(),
        groups: groups(stem),
    };
    let d = named(&g.name, &format!("When to use the {} component, what it takes and an example to change.", g.name));
    ask.page(&[("main", ask.view("component", &shown))], Document { shared, frames: g.fills, ..d })
}

fn index() -> String {
    let mut o = String::from(
        "# Surface kit\n\nChoose a component by what it is for, then read its page for its parameters, its keys and an example.\n`cargo surface parts dialog` prints the same page in a project.\n",
    );
    for g in groups("") {
        o += &format!("\n## {}\n\n", g.name);
        for i in g.items {
            o += &format!("- [{}](/kit/{}?_format=md): {}\n", i.name, i.stem, i.when)
        }
    }
    o + "\nTo change a component or write a new one, read [Make the kit your own](/kit/skill.md).\n"
}

fn people(q: &str) -> Vec<Person> {
    [
        ("ana", "Ana Ruiz", "Chooses the winter shelf. Reads about the sea."),
        ("ben", "Ben Okafor", "Looks after the harbour branch."),
        ("chloe", "Chloé Martin", "Mends the books that come back damaged."),
        ("dev", "Dev Shah", "Runs the reading group on Tuesdays."),
        ("ella", "Ella Nguyen", "Buys the new books."),
    ]
    .into_iter()
    .filter(|p| p.1.to_lowercase().contains(&q.to_lowercase()))
    .map(|(id, name, about)| Person { id: id.into(), name: name.into(), about: about.into() })
    .collect()
}

async fn file(ask: Ask, sent: Upload) -> Response {
    let mut sent = sent.most(2_100_000);
    let mut size = 0;
    let words = loop {
        match sent.next().await {
            Ok(Some(_)) => {}
            Ok(None) if size == 0 => break "Choose a file first.".into(),
            Ok(None) => break format!("{} kB arrived.", (size / 1000).max(1)),
            Err(_) => break "That is over 2 MB, or it did not all arrive.".into(),
        }
        while let Ok(Some(b)) = sent.chunk().await {
            size += b.len()
        }
    };
    sent.dismiss().await;
    if ask.patch {
        ask.answer().region("arrived", &ask.view("try-arrived", &Said { words })).send()
    } else {
        Redirect::to("/kit/sent").into_response()
    }
}

fn framed(ask: &Ask, stem: &str) -> Response {
    if !ALL.iter().any(|g| g.stem == stem && g.fills) {
        return StatusCode::NOT_FOUND.into_response();
    }
    ask.document(Document {
        body: ask.view(&format!("{stem}-example"), &Given::default()).to_string(),
        framed: true,
        ..named(stem, "An example from the kit.")
    })
}

fn or_back(ask: &Ask, to: &str, answer: impl FnOnce() -> Response) -> Response {
    if ask.patch { answer() } else { Redirect::to(to).into_response() }
}
const TITLES: [&str; 12] = [
    "Letters from the Coast",
    "Snow Diaries",
    "The Ferry Book",
    "Four Gardens",
    "A Field Guide to Fog",
    "The Lamp Room",
    "Harbour Songs",
    "Notes on Bread",
    "The Long Bridge",
    "Maps for Rain",
    "The Quiet Mill",
    "Salt and Timber",
];
const EACH: u32 = 4;

pub fn app() -> App {
    let mut views = vec![
        page::<KitPage>("components"),
        page::<ComponentPage>("component"),
        page::<OwnPage>("own").shared(),
        page::<ClassesPage>("classes").shared(),
        page::<words::Prose>("prose").shared(),
        page::<Tried>("try-answer"),
        page::<Markup>("try-markup"),
        page::<People>("try-people"),
        page::<Person>("try-person"),
        page::<Places>("try-places"),
        page::<Totals>("try-totals"),
        page::<Loan>("try-loan"),
        page::<Rest>("try-rest"),
        page::<Said>("try-arrived"),
        page::<Given>("mixed-example"),
    ];
    // A page's name has to last as long as the program, and these are read once as it starts.
    views.extend(ALL.iter().map(|g| page::<Given>(format!("{}-example", g.stem).leak())));
    App::new(concat!(env!("CARGO_MANIFEST_DIR"), "/kit"), 4400, views, |_| Router::new().merge(pages()).merge(tries()))
        .library(KIT)
        .library(BLOCKS)
}

fn pages() -> Router {
    Router::new()
        .route(
            "/kit",
            get(|ask: Ask| async move { kit(&ask, None) }).post(|ask: Ask, b: Bytes| async move {
                match take::<Draft>(&b) {
                    Ok(d) if ask.patch => answer(&ask, d, MIXED.trim_end()),
                    Ok(d) => kit(&ask, d.back.is_empty().then_some(d.source)),
                    Err(e) => e.into_response(),
                }
            }),
        )
        .route(
            "/kit/your-own",
            get(|ask: Ask| async move {
                let text = SKILL.splitn(3, "---\n").nth(2).unwrap_or(SKILL);
                let text = text.trim_start().split_once('\n').map_or(text, |t| t.1);
                ask.page(
                    &[("main", ask.view("own", &OwnPage { guide: prose(&ask, text) }))],
                    named("Make the kit your own", "Set the kit’s tokens, change a component, or write a new one."),
                )
            }),
        )
        .route(
            "/kit/classes",
            get(|ask: Ask| async move {
                ask.page(
                    &[("main", ask.view("classes", &ClassesPage::default()))],
                    named("Layout classes", "The classes that arrange things in a view, for when a component would be too much."),
                )
            }),
        )
        .route("/kit/skill.md", get(|| async { ([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], SKILL) }))
        .route(
            "/kit/{stem}",
            get(|Path(stem): Path<String>, ask: Ask| async move { one(&ask, &stem, None) }).post(
                |Path(stem): Path<String>, ask: Ask, b: Bytes| async move {
                    match take::<Draft>(&b) {
                        Ok(d) if ask.patch => answer(&ask, d, ALL.iter().find(|g| g.stem == stem).map_or("", |g| &g.example)),
                        Ok(d) => one(&ask, &stem, d.back.is_empty().then_some(d.source)),
                        Err(e) => e.into_response(),
                    }
                },
            ),
        )
}

fn tries() -> Router {
    Router::new()
        .route(
            "/try/people",
            get(|axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>, ask: Ask| async move {
                or_back(&ask, "/kit/picker", || {
                    let people = people(q.get("q").map_or("", |q| q));
                    ask.answer().region("readers-list", &ask.view("try-people", &People { people })).send()
                })
            }),
        )
        .route(
            "/try/people/{id}",
            get(|Path(id): Path<String>, ask: Ask| async move {
                let Some(p) = people("").into_iter().find(|p| p.id == id) else { return StatusCode::NOT_FOUND.into_response() };
                or_back(&ask, "/kit/hover-card", || ask.answer().region(&format!("person-{id}"), &ask.view("try-person", &p)).send())
            }),
        )
        .route(
            "/try/places",
            get(|ask: Ask| async move {
                or_back(&ask, "/kit/finder", || {
                    let places = groups("").into_iter().flat_map(|g| g.items).collect();
                    ask.answer().region("palette-list", &ask.view("try-places", &Places { places })).send()
                })
            }),
        )
        .route(
            "/try/totals",
            get(|ask: Ask| async move {
                tokio::time::sleep(std::time::Duration::from_millis(900)).await;
                or_back(&ask, "/kit/late", || {
                    ask.answer().region("totals", &ask.view("try-totals", &Totals { loans: 1_284, late: 37 })).send()
                })
            }),
        )
        .route(
            "/try/more",
            get(|ask: Ask| async move {
                or_back(&ask, "/kit/more", || {
                    let from: u32 = ask.query("after").parse().unwrap_or(2).clamp(2, 100);
                    let some: Vec<_> = TITLES.iter().zip(3..).filter(|(_, id)| *id > from).take(EACH as usize).collect();
                    let last = from + some.len() as u32;
                    let rest = Rest {
                        from: if (last as usize) < TITLES.len() + 2 { format!("/try/more?after={last}") } else { String::new() },
                        last,
                    };
                    some.iter()
                        .fold(ask.answer(), |a, (t, id)| {
                            a.put("loans", At::End, &ask.view("try-loan", &Loan { id: *id, title: t.to_string() }))
                        })
                        .region("loans-more", &ask.view("try-rest", &rest))
                        .send()
                })
            }),
        )
        .route("/try/notice", post(|ask: Ask| async move { or_back(&ask, "/kit/notices", || ask.answer().toast("List saved").send()) }))
        .route("/try/file", post(file))
        .route("/try/{stem}", get(|Path(stem): Path<String>, ask: Ask| async move { framed(&ask, &stem) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use surface::theme::Offer;
    #[test]
    fn every_component_has_a_place_on_the_index() {
        let placed: usize = groups("").iter().map(|g| g.items.len()).sum();
        assert_eq!(placed, ALL.len());
        assert_eq!(link("<Dialog.Title>"), "/kit/dialog");
        assert_eq!(link("cargo surface check"), "");
    }
    #[test]
    fn the_component_in_the_skill_can_be_built() {
        let file = |name: &str| {
            let all = words::read(SKILL, &link).blocks;
            all.into_iter().find(|b| b.name.ends_with(name)).unwrap_or_else(|| panic!("the skill has no {name}")).code
        };
        let own = [
            ("theme.json", "{\"language\":1}".into()),
            ("schema.json", SCHEMA.into()),
            ("stages.view.html", file("stages.view.html")),
            ("stages.css", file("stages.css")),
            ("example.view.html", file("stages.example.html")),
        ];
        let offer = Offer { parts: vec![KIT.at.into()], ..Offer::default() };
        let made = Theme::read(&offer, own.map(|(n, t): (_, String)| (n.into(), t)).into(), "example");
        assert!(made.is_ok(), "{}", made.err().unwrap()[0]);
    }
}
