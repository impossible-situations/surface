use crate::{data, models::*};
use axum::{
    Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use surface::view::{
    Moment, Money,
    reader::{Look, Reader, Unclear},
};
use surface::{
    Ask, Surface,
    http::Document,
    take,
    theme::{Theme, folder},
};

#[derive(Default)]
struct Demo {
    services: Mutex<Vec<Service>>,
    findings: Mutex<Vec<Finding>>,
    held: Mutex<String>,
    client: Mutex<Client>,
    ship: Mutex<Ship>,
    tick: Mutex<u32>,
    log: Mutex<Vec<Value>>,
}
type S = State<Arc<Demo>>;

const HARBOUR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/themes/harbour");
fn theme(ask: &Ask) -> Result<Arc<Theme>, Response> {
    static KEPT: Mutex<Option<(Vec<(String, String)>, Arc<Theme>)>> = Mutex::new(None);
    let own = folder(HARBOUR).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e).into_response())?;
    let mut kept = KEPT.lock().unwrap();
    if let Some((was, t)) = &*kept
        && *was == own
    {
        return Ok(t.clone());
    }
    let made = Theme::read(ask.surface.theme_parts(), own.clone(), "product", &ask.surface.files())
        .map_err(|f| (StatusCode::UNPROCESSABLE_ENTITY, f.iter().map(|x| format!("{x}\n")).collect::<String>()).into_response())?;
    Ok(kept.insert((own, Arc::new(made))).1.clone())
}
/// A page for everyone: no cookies are read, so one copy can be cached, as HTML or as markdown.
async fn shop(Path(id): Path<String>, ask: Ask) -> Result<Response, Response> {
    let (theme, reader) = (theme(&ask)?, ask.surface.anyone());
    let all: Vec<Value> =
        std::fs::read_to_string(format!("{HARBOUR}/data.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let data = all.into_iter().find(|p| p["product"]["id"] == id).ok_or_else(|| StatusCode::NOT_FOUND.into_response())?;
    if !theme.holds(&data) {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, "the data does not match schema.json").into_response());
    }
    let stopped = |_| (StatusCode::INTERNAL_SERVER_ERROR, "this page asks for too much work").into_response();
    if ask.wants_markdown()
        && let Some(text) = theme.markdown(&data, &reader)
    {
        return Ok(ask.markdown(text.map_err(stopped)?));
    }
    let body = theme.page(&data, &reader).map_err(stopped)?;
    Ok(ask.document(Document {
        title: data["product"]["name"].as_str().unwrap_or("").into(),
        kind: "shop",
        meta: vec![("description", data["product"]["about"].as_str().unwrap_or("").into())],
        sheet: Some(format!("/theme/{}.css", theme.id)),
        shared: true,
        head: format!("<link rel=\"alternate\" type=\"text/markdown\" href=\"/shop/{id}?_format=md\">"),
        body,
        ..Default::default()
    }))
}
/// The address holds a hash of the styles, so a browser can keep them for good.
fn brand(name: &str) -> (String, String) {
    let b = BRANDS.iter().find(|b| b.0 == name).unwrap_or(&BRANDS[0]);
    let css = format!("@layer brand{{:root{{--accent:{};--hue:{}}}}}", b.1, b.2);
    (surface::view::hashed(&format!("{}.css", b.0), css.as_bytes()), css)
}
type Answer = Result<Response, StatusCode>;

const BRANDS: [(&str, &str, u32); 3] =
    [("Fern", "oklch(0.44 0.07 158)", 158), ("Cobalt", "oklch(0.47 0.15 262)", 262), ("Plum", "oklch(0.45 0.13 340)", 340)];
const PLACES: [(&str, &str, Icon); 6] = [
    ("/services", "Services", Icon::Layers),
    ("/ship", "New ship", Icon::Rocket),
    ("/rollout", "Rollout", Icon::Activity),
    ("/findings", "Findings", Icon::ShieldAlert),
    ("/client", "App access", Icon::KeyRound),
    ("/parts", "Parts", Icon::Blocks),
];

impl Demo {
    fn sidebar(&self, ask: &Ask, path: &str) -> surface::view::View {
        let moving = self.services.lock().unwrap().iter().filter(|s| matches!(s.stage, Stage::Test | Stage::Canary)).count() as u32;
        let left = self.findings.lock().unwrap().len() as u32;
        let link = |i: usize, count| {
            let (href, name, icon) = PLACES[i];
            Link { href: href.into(), name: name.into(), icon, count }
        };
        let groups = vec![
            Group { name: "Releases".into(), links: vec![link(0, moving), link(1, 0), link(2, 0)] },
            Group { name: "Care".into(), links: vec![link(3, left), link(4, 0)] },
            Group { name: "This demo".into(), links: vec![link(5, 0)] },
        ];
        let at = PLACES.iter().map(|p| p.0).find(|p| path.starts_with(p)).unwrap_or(path);
        ask.view("sidebar", &Sidebar { path: at.into(), brands: BRANDS.map(|b| b.0.into()).into(), groups })
    }
    fn page(&self, ask: &Ask, path: &str, title: &str, main: surface::view::View) -> Response {
        let side = self.sidebar(ask, path);
        let mut attrs = vec![];
        if ask.cookie("rail") == "1" {
            attrs.push(("data-rail", String::new()))
        }
        let brand = brand(ask.cookie("brand")).0;
        ask.page(
            &[("sidebar", side), ("main", main)],
            Document {
                title: title.into(),
                attrs,
                head: format!("<link rel=\"stylesheet\" href=\"/brand/{brand}\">"),
                body: ask.view("outer", &Outer {}).to_string(),
                ..Default::default()
            },
        )
    }
    /// A refusal has to reach someone with no script, so it is a whole page for them.
    fn refuse(&self, ask: &Ask, path: &str, title: &str, main: surface::view::View) -> Response {
        if ask.patch {
            return ask.answer().region("main", &main).refused().send();
        }
        let mut r = self.page(ask, path, title, main);
        *r.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
        r
    }
    fn services(&self, ask: &Ask, query: &str, open: &str) -> surface::view::View {
        let all = self.services.lock().unwrap().clone();
        let here = all.iter().find(|s| s.id == open).cloned().unwrap_or_default();
        let q = query.trim().to_lowercase();
        let services: Vec<Service> =
            all.into_iter().filter(|s| [&s.name, &s.about, &s.team].iter().any(|x| x.to_lowercase().contains(&q))).collect();
        ask.view(
            "services",
            &ServicesPage {
                title: "Services".into(),
                query: query.into(),
                open: here.id.clone(),
                count: services.len() as u32,
                services,
                here,
            },
        )
    }
    fn findings(&self, ask: &Ask, open: &str) -> Response {
        let findings = self.findings.lock().unwrap().clone();
        let here = findings.iter().find(|f| f.id == open).cloned().unwrap_or_default();
        self.page(
            ask,
            "/findings",
            "Findings",
            ask.view("findings", &FindingsPage { title: "Findings".into(), open: here.id.clone(), findings, here }),
        )
    }
    fn client(&self, ask: &Ask, draft: &Client) -> surface::view::View {
        ask.view(
            "client",
            &ClientPage {
                title: "Reader portal".into(),
                reserved: ["iss", "sub", "aud", "exp"].map(String::from).into(),
                grant_types: ["authorization_code", "refresh_token", "client_credentials"].map(String::from).into(),
                draft: draft.clone(),
            },
        )
    }
    /// `ship` is drawn here after every change, and `ship-live` is drawn by its own script in the browser.
    fn ship(&self, ask: &Ask, view: &str, s: &Ship) -> surface::view::View {
        let zone = if s.zone.is_empty() { ask.reader.zone_name.clone() } else { s.zone.clone() };
        ask.view(
            view,
            &ShipPage {
                title: "New ship".into(),
                zone: zone.rsplit('/').next().unwrap_or("").replace('_', " "),
                ship: Ship { zone, ..s.clone() },
            },
        )
    }
    fn rollout(&self, ask: &Ask, refusal: &str) -> surface::view::View {
        let t = *self.tick.lock().unwrap();
        let m = |i: u32, u: &str| Member {
            id: format!("m{i}"),
            unit: u.into(),
            status: if t / 2 > i {
                Status::Deployed
            } else if t / 2 == i {
                Status::Deploying
            } else {
                Status::Waiting
            },
            note: format!("read {t}"),
        };
        let waves = [("Test", "Internal traffic"), ("Canary", "One store"), ("Live", "Every store")]
            .iter()
            .enumerate()
            .map(|(i, w)| Wave {
                name: w.0.into(),
                about: w.1.into(),
                state: if t / 2 > i as u32 {
                    Turn::Done
                } else if t / 2 == i as u32 {
                    Turn::Now
                } else {
                    Turn::Next
                },
            })
            .collect();
        ask.view(
            "rollout",
            &RolloutPage {
                title: "Rollout".into(),
                every: "1".into(),
                wave: (t / 2 + 1).min(3),
                refusal: refusal.into(),
                held: self.held.lock().unwrap().clone(),
                units: ["identity", "gateway", "customer"].map(String::from).into(),
                waves,
                members: vec![m(0, "identity"), m(1, "customer"), m(2, "gateway")],
            },
        )
    }
}

/// The path a form was posted from, for an answer that shows the same place again.
fn from(ask: &Ask) -> String {
    ask.headers
        .get(header::REFERER)
        .and_then(|r| r.to_str().ok())
        .and_then(|r| r.splitn(4, '/').nth(3))
        .map_or("/services".into(), |p| format!("/{p}"))
}

async fn save_client(State(a): S, ask: Ask, b: Bytes) -> Answer {
    let mut c: Client = take(&b)?;
    a.log.lock().unwrap().push(json!({"key": ask.attempt(), "client": c}));
    if c.name == "slow" {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await
    }
    if c.name == "taken" {
        c.error = "That name is already used by another app.".into();
        return Ok(a.refuse(&ask, "/client", "Client", a.client(&ask, &c)));
    }
    for (i, r) in c.rules.iter_mut().enumerate() {
        if r.id.starts_with("new-") {
            r.id = format!("{}", 100 + i)
        }
    }
    *a.client.lock().unwrap() = c.clone();
    Ok(if ask.patch {
        ask.answer().region("main", &a.client(&ask, &c)).toast("Saved").send()
    } else {
        Redirect::to("/client").into_response()
    })
}

async fn save_ship(State(a): S, ask: Ask, b: Bytes) -> Answer {
    let mut s: Ship = take(&b)?;
    let kept = a.ship.lock().unwrap().builds.clone();
    s.builds = s.builds.iter().filter_map(|x| kept.iter().find(|k| k.id == x.id).cloned()).collect();
    let mut said = "Released".to_string();
    if s.scheduled {
        s.error = match (s.at.as_str(), Reader::typed(&s.at, &s.zone)) {
            ("", _) => "Pick when it starts, or clear Schedule it.",
            (_, Err(Unclear::Skipped)) => "Clocks go forward over that time, so it never happens. Pick another.",
            (_, Err(Unclear::Twice)) => "Clocks go back over that time, so it happens twice. Pick another.",
            (_, Err(Unclear::Unreadable)) => "That is not a date and time.",
            (_, Ok(at)) => {
                said = format!("Starts {}", ask.reader.moment(at, Look::Usual));
                ""
            }
        }
        .into();
        if !s.error.is_empty() {
            let (path, view) = if from(&ask) == "/ship/live" { ("/ship/live", "ship-live") } else { ("/ship", "ship") };
            return Ok(a.refuse(&ask, path, "Ship", a.ship(&ask, view, &s)));
        }
    }
    *a.tick.lock().unwrap() = 0;
    a.held.lock().unwrap().clear();
    Ok(if ask.patch { ask.answer().toast(&said).to("/rollout").send() } else { Redirect::to("/rollout").into_response() })
}

/// One change to a ship that is not sent yet. The form carries all of it, so nothing is kept here.
async fn draft_ship(State(a): S, ask: Ask, b: Bytes) -> Answer {
    let mut s: Ship = take(&b)?;
    let kept = a.ship.lock().unwrap().clone();
    s.builds = s.builds.iter().filter_map(|x| kept.builds.iter().find(|k| k.id == x.id).cloned()).collect();
    for (act, id) in form_urlencoded::parse(&b) {
        let at = s.builds.iter().position(|x| x.id == id);
        match (&*act, at) {
            ("up", Some(i)) => {
                let x = s.builds.remove(i);
                s.builds.insert(i.saturating_sub(1), x)
            }
            ("down", Some(i)) => {
                let x = s.builds.remove(i);
                s.builds.insert((i + 1).min(s.builds.len()), x)
            }
            ("out", Some(i)) => {
                s.builds.remove(i);
            }
            ("discard", _) => {
                s = Ship { zone: s.zone, ..kept };
                break;
            }
            _ => {}
        }
    }
    let main = a.ship(&ask, "ship", &s);
    Ok(if ask.patch { ask.answer().region("main", &main).send() } else { a.page(&ask, "/ship", "Ship", main) })
}

async fn hold(State(a): S, ask: Ask, b: Bytes) -> Response {
    let why = form_urlencoded::parse(&b).find(|x| x.0 == "reason").map(|x| x.1.trim().to_string()).unwrap_or_default();
    if why.is_empty() {
        return a.refuse(&ask, "/rollout", "Rollout", a.rollout(&ask, "Say why, so the next person knows."));
    }
    *a.held.lock().unwrap() = why;
    if ask.patch {
        ask.answer().region("main", &a.rollout(&ask, "")).toast("Held").send()
    } else {
        Redirect::to("/rollout").into_response()
    }
}
async fn resume(State(a): S, ask: Ask) -> Response {
    a.held.lock().unwrap().clear();
    if ask.patch {
        ask.answer().region("main", &a.rollout(&ask, "")).toast("Resumed").send()
    } else {
        Redirect::to("/rollout").into_response()
    }
}

async fn act(State(a): S, Path((id, act)): Path<(String, String)>, ask: Ask) -> Answer {
    let said = {
        let mut all = a.services.lock().unwrap();
        let s = all.iter_mut().find(|s| s.id == id).ok_or(StatusCode::NOT_FOUND)?;
        s.changed = Reader::now();
        match (act.as_str(), s.stage) {
            ("promote", Stage::Test) => {
                s.stage = Stage::Canary;
                format!("{} {} is in canary", s.name, s.next)
            }
            ("promote", Stage::Canary) => {
                s.stage = Stage::Live;
                s.live = s.next.clone();
                s.commits.clear();
                format!("{} {} is live", s.name, s.next)
            }
            ("hold", _) => {
                s.health = Health::Held;
                format!("{} is held", s.name)
            }
            ("resume", _) => {
                s.health = Health::Good;
                format!("{} can move again", s.name)
            }
            _ => return Err(StatusCode::CONFLICT),
        }
    };
    let back = from(&ask);
    if !ask.patch {
        return Ok(Redirect::to(&back).into_response());
    }
    let (path, query) = back.split_once('?').unwrap_or((&back, ""));
    let q = form_urlencoded::parse(query.as_bytes()).find(|x| x.0 == "q").map(|x| x.1.into_owned()).unwrap_or_default();
    Ok(ask
        .answer()
        .region("sidebar", &a.sidebar(&ask, path))
        .region("main", &a.services(&ask, &q, path.strip_prefix("/services/").unwrap_or("")))
        .toast(&said)
        .send())
}

async fn done(State(a): S, Path(id): Path<String>, ask: Ask) -> Response {
    let to = {
        let mut all = a.findings.lock().unwrap();
        let at = all.iter().position(|f| f.id == id);
        if let Some(i) = at {
            all.remove(i);
        }
        at.and_then(|i| all.get(i).or(all.last())).map_or("/findings".into(), |f| format!("/findings/{}", f.id))
    };
    if ask.patch { ask.answer().toast("Off your list").to(&to).send() } else { Redirect::to(&to).into_response() }
}
async fn look(ask: Ask, b: Bytes) -> Response {
    let mut r = Redirect::to(&from(&ask)).into_response();
    for (k, v) in
        form_urlencoded::parse(&b).filter(|x| ["brand", "scheme"].contains(&&*x.0) && x.1.chars().all(|c| c.is_ascii_alphabetic()))
    {
        if let Ok(c) = format!("{k}={v}; Path=/; Max-Age=31536000; SameSite=Lax").parse() {
            r.headers_mut().append(header::SET_COOKIE, c);
        }
    }
    r
}
async fn reset(State(a): S) -> Redirect {
    *a.services.lock().unwrap() = data::services();
    *a.findings.lock().unwrap() = data::findings();
    *a.tick.lock().unwrap() = 0;
    a.held.lock().unwrap().clear();
    Redirect::to("/services")
}
async fn palette(State(a): S, ask: Ask) -> Response {
    let link = |href: String, name: &str, icon: Icon| Link { href, name: name.into(), icon, count: 0 };
    let mut goes: Vec<Link> = PLACES.iter().map(|x| link(x.0.into(), x.1, x.2)).collect();
    goes.extend(a.services.lock().unwrap().iter().map(|s| link(format!("/services/{}", s.id), &s.name, Icon::Box)));
    ask.answer().region("palette-list", &ask.view("palette", &Palette { goes })).send()
}
fn people() -> Vec<Person> {
    [
        ("ana", "Ana Ruiz", "Platform"),
        ("ben", "Ben Okafor", "Stores"),
        ("chloe", "Chloé Martin", "Payments"),
        ("dev", "Dev Shah", "Platform"),
        ("ella", "Ella Nguyen", "Stores"),
        ("finn", "Finn Walsh", "Payments"),
    ]
    .map(|(id, name, team)| Person { id: id.into(), name: name.into(), team: team.into() })
    .into()
}
async fn find_people(Query(q): Query<HashMap<String, String>>, ask: Ask) -> Response {
    let want = q.get("q").map(|q| q.trim().to_lowercase()).unwrap_or_default();
    let people = people().into_iter().filter(|p| p.name.to_lowercase().contains(&want)).collect();
    ask.answer().region("readers-list", &ask.view("people", &People { people })).send()
}
async fn person(Path(id): Path<String>, ask: Ask) -> Answer {
    let person = people().into_iter().find(|p| p.id == id).ok_or(StatusCode::NOT_FOUND)?;
    Ok(ask.answer().region(&format!("person-{id}"), &ask.view("person", &person)).send())
}
async fn for_row(view: &'static str, State(a): S, Path(id): Path<String>, ask: Ask) -> Answer {
    let s = a.services.lock().unwrap().iter().find(|s| s.id == id).cloned().ok_or(StatusCode::NOT_FOUND)?;
    Ok(if ask.patch {
        ask.answer().region(view, &ask.view(view, &s)).send()
    } else {
        Redirect::to(&format!("/services/{id}")).into_response()
    })
}

pub fn routes(_: Surface) -> Router {
    let r = |id: &str, claim: &str, kind, pairs| Rule {
        id: id.into(),
        claim: claim.into(),
        kind,
        value: "x".into(),
        from: "site.code".into(),
        pairs,
    };
    let a = Arc::new(Demo {
        services: data::services().into(),
        findings: data::findings().into(),
        client: Client {
            name: "Portal".into(),
            grants: vec!["authorization_code".into(), "refresh_token".into()],
            rules: vec![
                r("1", "tier", Source::Const, vec![]),
                r("2", "store", Source::FromMap, vec![Pair { id: "1".into(), key: "a".into(), value: "b".into() }]),
            ],
            ..Default::default()
        }
        .into(),
        ship: Ship {
            builds: ["identity", "gateway", "customer"]
                .iter()
                .enumerate()
                .map(|(i, s)| Build {
                    id: s.to_string(),
                    service: s.to_string(),
                    version: format!("26.52{i}.1"),
                    change: "images".into(),
                    config: i == 1,
                })
                .collect(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    });
    let mut app =
        Router::new()
            .route(
                "/services",
                get(|State(a): S, Query(q): Query<HashMap<String, String>>, ask: Ask| async move {
                    let main = a.services(&ask, q.get("q").map_or("", |s| s), "");
                    a.page(&ask, "/services", "Services", main)
                }),
            )
            .route(
                "/services/{id}",
                get(|State(a): S, Path(id): Path<String>, ask: Ask| async move {
                    let main = a.services(&ask, "", &id);
                    a.page(&ask, "/services", "Services", main)
                }),
            )
            .route("/services/{id}/menu", get(|a: S, id: Path<String>, ask: Ask| for_row("row-menu", a, id, ask)))
            .route("/services/{id}/release", get(|a: S, id: Path<String>, ask: Ask| for_row("release-row", a, id, ask)))
            .route("/services/{id}/{act}", post(act))
            .route("/palette", get(palette))
            .route("/findings", get(|State(a): S, ask: Ask| async move { a.findings(&ask, "") }))
            .route("/findings/{id}", get(|State(a): S, Path(id): Path<String>, ask: Ask| async move { a.findings(&ask, &id) }))
            .route("/findings/{id}/done", post(done))
            .route(
                "/parts",
                get(|State(a): S, ask: Ask| async move {
                    let main = ask.view(
                        "parts",
                        &PartsPage {
                            title: "Parts".into(),
                            when: Moment(Reader::now().0 - 97_200),
                            cost: Money { minor: 1_284_050, currency: "AUD".into() },
                            many: 1284,
                        },
                    );
                    a.page(&ask, "/parts", "Parts", main)
                }),
            )
            .route("/parts/people", get(find_people))
            .route("/parts/people/{id}", get(person))
            .route(
                "/toast",
                post(|ask: Ask| async move {
                    if ask.patch { ask.answer().toast("Saved").send() } else { Redirect::to("/parts").into_response() }
                }),
            )
            .route("/look", post(look))
            .route("/reset", post(reset))
            .route(
                "/client",
                get(|State(a): S, ask: Ask| async move {
                    let c = a.client.lock().unwrap().clone();
                    a.page(&ask, "/client", "Client", a.client(&ask, &c))
                })
                .post(save_client),
            )
            .route(
                "/ship",
                get(|State(a): S, ask: Ask| async move {
                    let s = a.ship.lock().unwrap().clone();
                    a.page(&ask, "/ship", "Ship", a.ship(&ask, "ship", &s))
                })
                .post(save_ship),
            )
            .route(
                "/ship/live",
                get(|State(a): S, ask: Ask| async move {
                    let s = a.ship.lock().unwrap().clone();
                    a.page(&ask, "/ship/live", "Ship", a.ship(&ask, "ship-live", &s))
                }),
            )
            .route("/ship/draft", get(|| async { Redirect::to("/ship") }).post(draft_ship))
            .route(
                "/rollout",
                get(|State(a): S, ask: Ask| async move {
                    if ask.patch && !ask.ahead {
                        let mut t = a.tick.lock().unwrap();
                        if *t < 6 && a.held.lock().unwrap().is_empty() {
                            *t += 1
                        }
                    }
                    a.page(&ask, "/rollout", "Rollout", a.rollout(&ask, ""))
                }),
            )
            .route("/shop/{id}", get(shop))
            .route("/shop/bag", post(|| async { Redirect::to("/shop/tide-mug") }))
            .route(
                "/theme/{f}",
                get(|ask: Ask| async move {
                    theme(&ask).map(|t| {
                        (
                            [(header::CONTENT_TYPE, "text/css"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")],
                            t.css.clone(),
                        )
                    })
                }),
            )
            .route("/hold", post(hold))
            .route("/resume", post(resume))
            .route(
                "/brand/{f}",
                get(|Path(f): Path<String>| async move {
                    let (now, css) = brand(f.split('.').next().unwrap_or(""));
                    (
                        [
                            (header::CONTENT_TYPE, "text/css"),
                            (header::CACHE_CONTROL, if f == now { "public, max-age=31536000, immutable" } else { "no-cache" }),
                        ],
                        css,
                    )
                }),
            );
    if std::env::var_os("SURFACE_TEST").is_some() {
        app = app
            .route("/loose.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], "window.loose=1") }))
            .route("/log", get(|State(a): S| async move { serde_json::to_string(&*a.log.lock().unwrap()).unwrap() }))
            .route(
                "/render/{name}",
                post(|Path(n): Path<String>, ask: Ask, b: String| async move {
                    ask.view(&n, &serde_json::from_str::<Value>(&b).unwrap()).to_string()
                }),
            );
    }
    app.with_state(a)
}
