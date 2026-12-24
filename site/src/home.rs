use crate::tour::TOURS;
use axum::{Router, http::header, routing::get};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, hint::black_box, sync::LazyLock, time::Instant};
use surface::{
    App, Ask, Model,
    http::Document,
    page,
    view::{self, Moment},
};
use surface_kit::{BLOCKS, KIT};

#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Site {
    pub name: String,
    pub href: String,
    pub about: String,
    pub from: String,
    pub unlock: String,
    pub sent: String,
    pub script: String,
    pub share: u32,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct HomePage {
    pub core: String,
    pub gives: Vec<Line>,
    pub begin: String,
    pub sites: Vec<Site>,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Hello {
    pub at: Moment,
    pub patch: String,
}

#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Line {
    pub name: String,
    pub text: String,
    pub cost: String,
    pub share: u32,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Costs {
    pub choice: String,
    pub number: String,
    pub picker: String,
    pub slider: String,
    pub order: String,
    pub tree: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct FrameworkPage {
    pub costs: Costs,
    pub steps: Vec<Line>,
    pub ways: Vec<Line>,
    pub sends: Vec<Line>,
    pub layers: Vec<Line>,
    pub refused: Vec<String>,
    pub limits: Vec<String>,
    pub view: String,
    pub model: String,
    pub handler: String,
    pub faults: String,
    pub reads: String,
    pub writes: String,
    pub plugs: String,
}

#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Bar {
    pub of: String,
    pub from: u32,
    pub wide: u32,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Weighed {
    pub name: String,
    pub path: String,
    pub total: String,
    pub said: String,
    pub bars: Vec<Bar>,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Drawn {
    pub time: String,
    pub rate: String,
    pub bytes: String,
    pub slow: bool,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Beside {
    pub name: String,
    pub here: String,
    pub base: String,
    pub ui: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct MeasuresPage {
    pub whole: String,
    pub pieces: Vec<Bar>,
    pub modules: Vec<Line>,
    pub kit: Vec<Beside>,
    pub first: String,
    pub sites: Vec<Weighed>,
    pub held: Vec<String>,
    pub drawn: Drawn,
}

#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Listing {
    pub name: String,
    pub text: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct StartPage {
    pub install: String,
    pub make: String,
    pub broken: Listing,
    pub edits: Vec<Listing>,
    pub parts: String,
    pub release: String,
    pub prompt: String,
}

/// `tests/start.py` does these steps, so the page cannot tell people to do something that does not work.
#[derive(Deserialize)]
struct Steps {
    install: String,
    make: Vec<String>,
    broken: Broken,
    edits: Vec<Edit>,
    release: Vec<String>,
    prompt: Vec<String>,
}
#[derive(Deserialize)]
struct Broken {
    file: String,
    says: Vec<String>,
}
#[derive(Deserialize)]
struct Edit {
    file: String,
    place: String,
    code: Vec<String>,
}
static STEPS: LazyLock<Steps> =
    LazyLock::new(|| serde_json::from_str(include_str!("../start.json")).unwrap_or_else(|e| panic!("start.json: {e}")));
const SKILL: &str = include_str!("../../crates/cargo-surface/skill/SKILL.md");

/// Written by `tests/weigh.py`.
#[derive(Deserialize)]
struct Measures {
    pages: Vec<Page>,
    files: BTreeMap<String, u32>,
}
#[derive(Deserialize)]
struct Page {
    site: String,
    path: String,
    page: u32,
    styles: u32,
    scripts: u32,
    fonts: u32,
}
impl Page {
    fn total(&self) -> u32 {
        self.page + self.styles + self.scripts + self.fonts
    }
}
static MEASURES: LazyLock<Measures> =
    LazyLock::new(|| serde_json::from_str(include_str!("../measures.json")).unwrap_or_else(|e| panic!("measures.json: {e}")));
#[derive(Deserialize)]
struct Told {
    gives: Vec<Row>,
    steps: Vec<Row>,
    ways: Vec<Row>,
    sends: Vec<Row>,
    layers: Vec<Row>,
    refused: Vec<String>,
    limits: Vec<String>,
    kit: Vec<Control>,
    modules: Vec<Row>,
    held: Vec<String>,
    code: BTreeMap<String, Vec<String>>,
}
/// `file` names a script whose weight is the cost, so it cannot be out of step with the build that was weighed.
#[derive(Deserialize)]
struct Row {
    name: String,
    text: String,
    #[serde(default)]
    cost: String,
    #[serde(default)]
    file: String,
}
/// A control in the kit, and what the same one adds to a page in two libraries. No `file` means that ours has no script.
#[derive(Deserialize)]
struct Control {
    name: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    base: u32,
    #[serde(default)]
    ui: u32,
}
static TOLD: LazyLock<Told> =
    LazyLock::new(|| serde_json::from_str(include_str!("../framework.json")).unwrap_or_else(|e| panic!("framework.json: {e}")));

const TIMES: u32 = 1000;

fn size(bytes: u32) -> String {
    if bytes < 1000 {
        format!("{bytes} B")
    } else if bytes < 100_000 {
        format!("{:.1} kB", bytes as f64 / 1000.0)
    } else {
        format!("{} kB", bytes / 1000)
    }
}
fn grouped(n: u32) -> String {
    let s = n.to_string();
    s.bytes()
        .enumerate()
        .flat_map(|(i, b)| ((i > 0 && (s.len() - i).is_multiple_of(3)).then_some(',')).into_iter().chain([b as char]))
        .collect()
}
/// How much a script weighs, or nothing when it was not weighed.
pub fn weight(name: &str) -> String {
    MEASURES.files.get(name).map_or(String::new(), |b| size(*b))
}
fn lines(rows: &[Row]) -> Vec<Line> {
    rows.iter()
        .map(|r| Line {
            name: r.name.clone(),
            text: r.text.clone(),
            cost: if r.file.is_empty() { r.cost.clone() } else { weight(&r.file) },
            share: 0,
        })
        .collect()
}

fn home() -> HomePage {
    let most = MEASURES.pages.iter().map(Page::total).max().unwrap_or(1);
    HomePage {
        core: weight("core.js"),
        gives: lines(&TOLD.gives),
        begin: format!("{}\n{}", install(), STEPS.make.join("\n")),
        sites: TOURS
            .iter()
            .filter(|t| !["home", "kit"].contains(&t.site.as_str()))
            .map(|t| {
                let weighed = MEASURES.pages.iter().find(|p| p.site == t.site);
                Site {
                    name: t.name.clone(),
                    href: t.href.clone(),
                    about: t.about.clone(),
                    from: t.from.clone(),
                    unlock: t.unlocks.first().cloned().unwrap_or_default(),
                    sent: weighed.map_or(String::new(), |p| size(p.total())),
                    script: weighed.map_or(String::new(), |p| size(p.scripts)),
                    share: weighed.map_or(0, |p| p.total() * 100 / most),
                }
            })
            .collect(),
    }
}
fn install() -> String {
    STEPS.install.replace("{from}", env!("CARGO_PKG_REPOSITORY"))
}
fn start() -> StartPage {
    StartPage {
        install: install(),
        make: STEPS.make.join("\n"),
        release: STEPS.release.join("\n"),
        broken: Listing { name: STEPS.broken.file.clone(), text: STEPS.broken.says.join("\n") },
        edits: STEPS.edits.iter().map(|e| Listing { name: format!("{}, {}", e.file, e.place), text: e.code.join("\n") }).collect(),
        parts: "cargo surface parts\ncargo surface add dialog".into(),
        prompt: STEPS.prompt.join("\n").replace("{install}", &install()),
    }
}
fn framework() -> FrameworkPage {
    let code = |name: &str| TOLD.code[name].join("\n");
    let script = |name: &str| format!("{} of script", weight(name));
    FrameworkPage {
        costs: Costs {
            choice: "No script".into(),
            number: script("step-by.js"),
            picker: script("pick-from.js"),
            slider: script("slide-ends.js"),
            order: script("re-order.js"),
            tree: script("tree-view.js"),
        },
        steps: lines(&TOLD.steps),
        ways: lines(&TOLD.ways),
        sends: lines(&TOLD.sends),
        layers: lines(&TOLD.layers),
        refused: TOLD.refused.clone(),
        limits: TOLD.limits.clone(),
        view: code("view"),
        model: code("model"),
        handler: code("handler"),
        faults: code("faults"),
        reads: code("reads"),
        writes: code("writes"),
        plugs: code("plugs"),
    }
}
fn measures() -> MeasuresPage {
    let most = MEASURES.pages.iter().map(Page::total).max().unwrap_or(1);
    let weights: Vec<u32> = TOLD.modules.iter().map(|m| MEASURES.files.get(&m.file).copied().unwrap_or(0)).collect();
    let whole: u32 = weights.iter().sum();
    let pieces = weights
        .iter()
        .enumerate()
        .scan(0, |sum, (i, bytes)| {
            let from = *sum * 1000 / whole.max(1);
            *sum += bytes;
            let to = *sum * 1000 / whole.max(1);
            Some(Bar {
                of: ["scripts", "page", "styles"][if i == 0 { 0 } else { 1 + i % 2 }].into(),
                from,
                wide: (to - from).saturating_sub(if to == 1000 { 0 } else { 2 }).max(1),
            })
        })
        .collect();
    let theirs = |b: u32| if b == 0 { "Not in it".into() } else { size(b) };
    MeasuresPage {
        kit: TOLD.kit.iter().map(|c| Beside { name: c.name.clone(), here: if c.file.is_empty() { "No script".into() } else { weight(&c.file) }, base: theirs(c.base), ui: theirs(c.ui) }).collect(),
        first: "The compressed size of the first page of each section, with an empty cache and before any interaction. The bar at the foot of the page is left out.".into(),
        whole: size(whole), pieces, modules: lines(&TOLD.modules),
        sites: MEASURES.pages.iter().map(|p| {
            let mut from = 0;
            let bars = [("page", p.page), ("styles", p.styles), ("scripts", p.scripts), ("fonts", p.fonts)].map(|(of, bytes)| { let bar = Bar { of: of.into(), from, wide: bytes * 1000 / most }; from += bar.wide; bar });
            Weighed { name: TOURS.iter().find(|t| t.site == p.site).map_or_else(|| p.site.clone(), |t| t.name.clone()), path: p.path.clone(), total: size(p.total()), said: format!("HTML {}, styles {}, scripts {}, typefaces {}", size(p.page), size(p.styles), size(p.scripts), size(p.fonts)), bars: bars.into() }
        }).collect(),
        held: TOLD.held.clone(), drawn: Drawn::default(),
    }
}
fn timed(ask: &Ask) -> Drawn {
    let (model, reader) = (home(), ask.surface.anyone());
    let bytes = ask.surface.view("home", &model, &reader).as_str().len() as u32;
    let start = Instant::now();
    for _ in 0..TIMES {
        black_box(ask.surface.view("home", black_box(&model), &reader));
    }
    let micros = start.elapsed().as_secs_f64() * 1e6 / TIMES as f64;
    Drawn {
        time: if micros < 1000.0 { format!("{micros:.1} microseconds") } else { format!("{:.1} milliseconds", micros / 1000.0) },
        rate: grouped((1e6 / micros) as u32),
        bytes: size(bytes),
        slow: cfg!(debug_assertions),
    }
}

fn named(title: &str, about: &str) -> Document {
    Document {
        title: format!("{title} · Surface"),
        shared: true,
        meta: vec![("description", about.into()), ("color-scheme", "light dark".into())],
        ..Default::default()
    }
}

pub fn app() -> App {
    let views = vec![
        page::<HomePage>("home").shared(),
        page::<Hello>("hello"),
        page::<StartPage>("start").shared(),
        page::<FrameworkPage>("framework").shared(),
        page::<MeasuresPage>("measures").shared(),
        page::<Drawn>("timed").shared(),
    ];
    App::new(env!("CARGO_MANIFEST_DIR"), 4400, views, |_| {
        Router::new()
            .route(
                "/",
                get(|ask: Ask| async move {
                    ask.page(
                        &[("main", ask.view("home", &home()))],
                        Document { title: "Surface".into(), ..named("", "A page framework for Rust services.") },
                    )
                }),
            )
            .route(
                "/hello",
                get(|ask: Ask| async move {
                    ask.answer()
                        .region("hello", &ask.view("hello", &Hello { at: view::reader::Reader::now(), patch: weight("patch.js") }))
                        .send()
                }),
            )
            .route(
                "/start",
                get(|ask: Ask| async move {
                    ask.page(
                        &[("main", ask.view("start", &start()))],
                        named("Get started", "Make an app with Surface by hand or with a coding agent, change it and build a release."),
                    )
                }),
            )
            .route("/skill.md", get(|| async { ([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], SKILL) }))
            .route(
                "/framework",
                get(|ask: Ask| async move {
                    ask.page(
                        &[("main", ask.view("framework", &framework()))],
                        named(
                            "Framework",
                            "What the build checks, what the server sends, how pages stay up to date, and the framework’s limits.",
                        ),
                    )
                }),
            )
            .route(
                "/measures",
                get(|ask: Ask| async move {
                    ask.page(
                        &[("main", ask.view("measures", &measures()))],
                        named("Measures", "What each section sends, what each script weighs, and how fast a page is drawn."),
                    )
                })
                .post(|ask: Ask| async move {
                    let drawn = timed(&ask);
                    if ask.patch {
                        ask.answer().region("drawn", &ask.view("timed", &drawn)).send()
                    } else {
                        ask.page(
                            &[("main", ask.view("measures", &MeasuresPage { drawn, ..measures() }))],
                            Document {
                                shared: false,
                                ..named("Measures", "What each section sends, what each script weighs, and how fast a page is drawn.")
                            },
                        )
                    }
                }),
            )
    })
    .library(KIT)
    .library(BLOCKS)
}
