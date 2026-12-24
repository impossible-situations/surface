use crate::{
    models::*,
    people::{MAY, called, may, me, named},
    world::{COLUMNS, GOODS, World},
};
use axum::{
    Router,
    body::Bytes,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use surface::view::{Money, View, reader::Reader};
use surface::{Ask, At, Feed, Patch, Surface, http::Document};

#[derive(Clone)]
enum Board {
    Changed(u32, String),
    Placed(u32, usize, String),
    Gone(u32, String),
    Here,
}
type Said = (u32, String);
type Moved = Vec<u32>;

pub struct App {
    world: Mutex<World>,
    board: Arc<Feed<Board>>,
    thread: Arc<Feed<Said>>,
    desk: Arc<Feed<Moved>>,
    shop: Arc<Feed<&'static str>>,
    pub stock: crate::stock::Stock,
}
pub type S = State<Arc<App>>;
type Answer = Result<Response, StatusCode>;

fn key(ask: &Ask) -> String {
    ask.attempt().into()
}
fn form(b: &[u8], n: &str) -> String {
    form_urlencoded::parse(b).find(|x| x.0 == n).map(|x| x.1.trim().to_string()).unwrap_or_default()
}
pub fn aud(minor: i64) -> Money {
    Money { minor, currency: "AUD".into() }
}

struct Here {
    app: Arc<App>,
    who: String,
}
impl Here {
    fn new(app: &Arc<App>, who: &str) -> Here {
        *app.world().here.entry(who.into()).or_default() += 1;
        app.board.send(Board::Here);
        Here { app: app.clone(), who: who.into() }
    }
}
impl Drop for Here {
    fn drop(&mut self) {
        if let Some(n) = self.app.world().here.get_mut(&self.who) {
            *n -= 1
        }
        self.app.board.send(Board::Here)
    }
}

impl App {
    pub fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }
    pub fn setting(&self) -> (u32, u32, u32) {
        let w = self.world();
        (w.delay, w.refuse, w.others)
    }
    pub fn sidebar(&self, ask: &Ask, path: &str) -> View {
        let link = |href: &str, name: &str, icon: Icon| Link { href: href.into(), name: name.into(), icon };
        let links = vec![
            link("/board", "Board", Icon::Columns3),
            link("/thread", "Thread", Icon::MessageSquare),
            link("/desk", "Desk", Icon::LineChart),
            link("/table", "Table", Icon::Rows3),
            link("/stock", "Stock", Icon::Cup),
            link("/ledger", "Ledger", Icon::ScrollText),
            link("/sheet", "Sheet", Icon::Rows3),
            link("/sale/mug", "Shop", Icon::Cup),
        ];
        let (delay, refuse, others) = self.setting();
        let shared = path.starts_with("/sale");
        ask.view(
            "sidebar",
            &Sidebar {
                path: path.into(),
                links,
                may: if shared { "" } else { may(ask) }.into(),
                choices: MAY.map(|p| Person { id: p.0.into(), name: p.1.into() }).into(),
                delay,
                refuse,
                others,
            },
        )
    }
    pub fn page(&self, ask: &Ask, path: &str, title: &str, main: View) -> Response {
        self.described(ask, path, title, "", main)
    }
    /// `about` is what a search shows under the title.
    fn described(&self, ask: &Ask, path: &str, title: &str, about: &str, main: View) -> Response {
        let shared = path.starts_with("/sale");
        let side = self.sidebar(ask, path);
        ask.page(
            &[("sidebar", side), ("main", main)],
            Document {
                title: title.into(),
                meta: vec![("description", about.into())],
                shared,
                body: ask.view("outer", &Outer {}).to_string(),
                ..Default::default()
            },
        )
    }
    pub async fn slow(&self) {
        let ms = self.world().delay;
        if ms > 0 {
            tokio::time::sleep(Duration::from_millis(ms.into())).await
        }
    }
    fn once(&self, key: &str) -> (bool, bool) {
        let mut w = self.world();
        if let Some(no) = w.done.get(key) {
            return (*no, true);
        }
        let no = w.refuses();
        if !key.is_empty() {
            w.done.insert(key.into(), no);
        }
        (no, false)
    }

    fn card(&self, ask: &Ask, w: &World, id: u32) -> Option<(usize, View)> {
        let (c, i) = w.card(id)?;
        let (x, who) = (&w.columns[c][i], me(ask));
        let starred = x.stars.contains(who);
        Some((
            c,
            ask.view(
                "card",
                &Card {
                    id: id.to_string(),
                    title: x.title.clone(),
                    who: called(&x.who),
                    cost: if may(ask) == "costs" { ask.reader.money(&aud(x.cost)) } else { String::new() },
                    edits: may(ask) != "read",
                    starred,
                    others: x.stars.len() as u32 - starred as u32,
                    before: if c > 0 { COLUMNS[c - 1].0.into() } else { String::new() },
                    after: COLUMNS.get(c + 1).map_or(String::new(), |c| c.0.into()),
                    version: x.version,
                },
            ),
        ))
    }
    /// Whoever asks is counted at once, so their name does not arrive after the page and push it down.
    fn here(&self, ask: &Ask, w: &World) -> String {
        let all: std::collections::BTreeSet<&str> = w.here.iter().filter(|x| *x.1 > 0).map(|x| x.0.as_str()).chain([me(ask)]).collect();
        let names: Vec<String> = all.into_iter().map(|x| if x == me(ask) { format!("{} (you)", called(x)) } else { called(x) }).collect();
        format!("Here now: {}", names.join(", "))
    }
    fn board(&self, ask: &Ask) -> View {
        let at = self.board.at();
        let w = self.world();
        let columns = (0..3)
            .map(|c| Column {
                id: COLUMNS[c].0.into(),
                name: COLUMNS[c].1.into(),
                cards: w.columns[c].iter().filter_map(|x| self.card(ask, &w, x.id).map(|x| x.1)).collect(),
            })
            .collect();
        let mine = ask.view(
            "card",
            &Card {
                id: "new".into(),
                title: "{title}".into(),
                who: called(me(ask)),
                edits: true,
                after: "doing".into(),
                ..Default::default()
            },
        );
        ask.view("board", &BoardPage { me: called(me(ask)), at, here: self.here(ask, &w), edits: may(ask) != "read", mine, columns })
    }
    fn told<'a>(&self, ask: &'a Ask, what: &Board) -> Option<Patch<'a>> {
        let (w, a) = (self.world(), ask.answer());
        Some(match what {
            Board::Changed(id, by) => a.by(by).region(&format!("card-{id}"), &self.card(ask, &w, *id)?.1),
            Board::Placed(id, to, by) => a.by(by).put(COLUMNS[*to].0, At::Start, &self.card(ask, &w, *id).filter(|x| x.0 == *to)?.1),
            Board::Gone(id, by) => a.by(by).gone(&format!("card-{id}")),
            Board::Here => a.words("here", &self.here(ask, &w)),
        })
    }

    fn line(&self, ask: &Ask, x: &crate::world::Line) -> View {
        ask.view(
            "line",
            &Line { id: x.id.to_string(), mine: x.who == me(ask), who: called(&x.who), words: x.words.clone(), version: x.version },
        )
    }
    fn thread(&self, ask: &Ask) -> View {
        let at = self.thread.at();
        let lines = self.world().lines.iter().map(|x| self.line(ask, x)).collect();
        ask.view(
            "thread",
            &ThreadPage {
                me: called(me(ask)),
                at,
                lines,
                mine: ask.view("line", &Line { id: "new".into(), who: called(me(ask)), words: "{words}".into(), mine: true, version: 0 }),
            },
        )
    }
    fn say(&self, who: &str, words: &str, key: &str) -> u32 {
        let mut w = self.world();
        let id = w.next();
        w.lines.push(crate::world::Line { id, who: who.into(), words: words.into(), version: 1 });
        self.thread.send((id, key.into()));
        id
    }

    fn cell(&self, ask: &Ask, w: &World, i: usize) -> View {
        let c = w.cells[i];
        ask.view(
            "cell",
            &Cell {
                id: i as u32,
                name: format!("S{i:03}"),
                price: aud(c.price),
                way: if c.up { "up" } else { "down" }.into(),
                version: c.version,
            },
        )
    }
    fn worth(&self, ask: &Ask, w: &World) -> Money {
        let own = me(ask).len() as i64;
        aud(w.cells.iter().enumerate().map(|(i, c)| c.price * (i as i64 % 5 + own)).sum())
    }

    fn row(ask: &Ask, x: &crate::world::Row) -> View {
        ask.view("row", &Row { id: x.id.to_string(), label: x.label.clone(), version: x.version })
    }

    fn yours(&self, ask: &Ask, refusal: &str) -> View {
        let (w, who, empty) = (self.world(), me(ask), Default::default());
        let bag = w.bags.get(who).unwrap_or(&empty);
        let off = if may(ask) == "costs" { 90 } else { 100 };
        let lines: Vec<BagLine> = GOODS
            .iter()
            .map(|g| {
                let many = *bag.get(g.0).unwrap_or(&0);
                BagLine { id: g.0.into(), name: g.1.into(), many, sum: aud(g.3 * many as i64 * off / 100) }
            })
            .collect();
        ask.view(
            "yours",
            &Yours {
                at: ask.query("at").into(),
                hello: format!("Hello {}.{}", called(who), if off < 100 { " Your 10% off is in these prices." } else { "" }),
                refusal: refusal.into(),
                total: aud(lines.iter().map(|l| l.sum.minor).sum()),
                lines,
            },
        )
    }
}

async fn add_card(State(a): S, ask: Ask, b: Bytes) -> Answer {
    a.slow().await;
    let (title, key) = (form(&b, "title"), key(&ask));
    if may(&ask) == "read" {
        return Err(StatusCode::FORBIDDEN);
    }
    let (no, again) = a.once(&key);
    if no || title.is_empty() {
        return Ok(ask.answer().toast("The board is full just now. Your words are back in the box.").refused().send());
    }
    let id = {
        let mut w = a.world();
        let id = if again {
            w.last
        } else {
            let id = w.next();
            w.columns[0]
                .insert(0, crate::world::Card { id, title, who: me(&ask).into(), cost: 9000, stars: Default::default(), version: 1 });
            id
        };
        a.board.send(Board::Placed(id, 0, key));
        id
    };
    if !ask.patch {
        return Ok(Redirect::to("/board").into_response());
    }
    let html = a.card(&ask, &a.world(), id).ok_or(StatusCode::NOT_FOUND)?.1;
    Ok(ask.answer().put("todo", At::Start, &html).send())
}
async fn move_card(State(a): S, Path(id): Path<u32>, ask: Ask, b: Bytes) -> Answer {
    a.slow().await;
    let (to, key) = (form(&b, "to"), key(&ask));
    if may(&ask) == "read" {
        return Err(StatusCode::FORBIDDEN);
    }
    let (no, again) = a.once(&key);
    if no {
        return Ok(ask.answer().toast("Someone locked that card, so it is back where it was.").refused().send());
    }
    let to = COLUMNS.iter().position(|c| c.0 == to);
    {
        let mut w = a.world();
        if !again && !w.shift(id, to) {
            return Err(StatusCode::NOT_FOUND);
        }
        a.board.send(to.map_or(Board::Gone(id, key.clone()), |to| Board::Placed(id, to, key.clone())));
    }
    if !ask.patch {
        return Ok(Redirect::to("/board").into_response());
    }
    let made = a.told(&ask, &to.map_or(Board::Gone(id, key.clone()), |to| Board::Placed(id, to, key)));
    Ok(made.unwrap_or_else(|| ask.answer()).send())
}
async fn star(State(a): S, Path(id): Path<u32>, ask: Ask, b: Bytes) -> Answer {
    a.slow().await;
    let key = key(&ask);
    if may(&ask) == "read" {
        return Err(StatusCode::FORBIDDEN);
    }
    let (no, again) = a.once(&key);
    if no {
        return Ok(ask.answer().toast("That star did not stick.").refused().send());
    }
    if !again {
        let mut w = a.world();
        let (c, i) = w.card(id).ok_or(StatusCode::NOT_FOUND)?;
        let x = &mut w.columns[c][i];
        if form(&b, "on").is_empty() {
            x.stars.remove(me(&ask));
        } else {
            x.stars.insert(me(&ask).into());
        }
        x.version += 1;
    }
    a.board.send(Board::Changed(id, key.clone()));
    if !ask.patch {
        return Ok(Redirect::to("/board").into_response());
    }
    Ok(a.told(&ask, &Board::Changed(id, key)).unwrap_or_else(|| ask.answer()).send())
}

async fn say(State(a): S, ask: Ask, b: Bytes) -> Answer {
    a.slow().await;
    let (words, key) = (form(&b, "words"), key(&ask));
    let (no, again) = a.once(&key);
    if no || words.is_empty() {
        return Ok(ask.answer().toast("That message was not taken. Your words are back in the box.").refused().send());
    }
    let id = if again { a.world().last } else { a.say(me(&ask), &words, &key) };
    if words.starts_with("/ask") {
        let a = a.clone();
        tokio::spawn(async move {
            let id = a.say("helper", "…", "");
            for n in 1..=120 {
                tokio::time::sleep(Duration::from_millis(25)).await;
                if let Some(x) = a.world().lines.iter_mut().find(|x| x.id == id) {
                    x.words = (1..=n).map(|i| format!("word{i} ")).collect();
                    x.version += 1
                }
                a.thread.send((id, String::new()));
            }
        });
    }
    if !ask.patch {
        return Ok(Redirect::to("/thread").into_response());
    }
    let html = {
        let w = a.world();
        let x = w.lines.iter().find(|x| x.id == id).ok_or(StatusCode::NOT_FOUND)?;
        a.line(&ask, x)
    };
    Ok(ask.answer().put("lines", At::End, &html).send())
}

async fn table(State(a): S, ask: Ask) -> Response {
    let n = ask.query("rows").parse::<usize>().unwrap_or(1000).min(10_000);
    if a.world().rows.is_empty() || !ask.query("rows").is_empty() {
        a.world().fill(n)
    }
    a.page(&ask, "/table", "Table", a.table(&ask))
}
impl App {
    fn table(&self, ask: &Ask) -> View {
        let w = self.world();
        ask.view(
            "table",
            &TablePage {
                me: called(me(ask)),
                count: w.rows.len() as u32,
                rows: ask.query("rows").into(),
                whole: ask.query("whole") == "1",
                list: w.rows.iter().map(|x| App::row(ask, x)).collect(),
            },
        )
    }
}
async fn change(State(a): S, ask: Ask, b: Bytes) -> Response {
    let act = form(&b, "act");
    let (mut p, whole) = (ask.answer(), ask.query("whole") == "1" || act == "fill" || act == "clear");
    {
        let mut w = a.world();
        match act.as_str() {
            "fill" => {
                let n = w.rows.len().max(1000);
                w.fill(n)
            }
            "clear" => w.rows.clear(),
            "tenth" => {
                for x in w.rows.iter_mut().step_by(10) {
                    x.label += " !";
                    x.version += 1;
                    if !whole {
                        p = p.region(&format!("row-{}", x.id), &App::row(&ask, x))
                    }
                }
            }
            "swap" if w.rows.len() > 998 => {
                w.rows.swap(1, 998);
                let id = |i: usize| format!("row-{}", w.rows[i].id);
                if !whole {
                    p = p.shift(&id(1), "rows", At::Before(&id(2))).shift(
                        &id(998),
                        "rows",
                        w.rows.get(999).map(|_| id(999)).as_deref().map_or(At::End, At::Before),
                    )
                }
            }
            "more" => {
                let from = w.rows.len();
                w.more(1000);
                if !whole {
                    for x in &w.rows[from..] {
                        p = p.put("rows", At::End, &App::row(&ask, x))
                    }
                }
            }
            _ => {}
        }
    }
    if !ask.patch {
        return Redirect::to("/table").into_response();
    }
    if whole { p.region("main", &a.table(&ask)).send() } else { p.send() }
}
async fn drop_row(State(a): S, Path(id): Path<u32>, ask: Ask) -> Response {
    a.slow().await;
    if a.once(&key(&ask)).0 {
        return ask.answer().toast("That row is needed, so it is back.").refused().send();
    }
    a.world().rows.retain(|x| x.id != id);
    if ask.patch { ask.answer().gone(&format!("row-{id}")).send() } else { Redirect::to("/table").into_response() }
}

async fn sheet(State(a): S, ask: Ask) -> Response {
    let n = ask.query("rows").parse::<u32>().unwrap_or(1000).min(10_000);
    let lines = (1..=n).map(|i| SheetLine { id: i.to_string(), label: format!("row {i}") }).collect();
    a.page(&ask, "/sheet", "Sheet", ask.view("sheet", &SheetPage { me: called(me(&ask)), sheet: Sheet { picked: String::new(), lines } }))
}

fn stock(n: u32) -> String {
    if n == 0 { "Sold out".into() } else { format!("{n} left") }
}
async fn shop(State(a): S, Path(id): Path<String>, mut ask: Ask) -> Answer {
    ask.reader = ask.surface.anyone();
    let at = a.shop.at();
    let g = GOODS.iter().find(|g| g.0 == id).ok_or(StatusCode::NOT_FOUND)?;
    let left = a.world().stock[g.0];
    let main = ask.view(
        "shop",
        &ShopPage {
            at,
            id: g.0.into(),
            other: GOODS.iter().find(|o| o.0 != g.0).unwrap().0.into(),
            name: g.1.into(),
            about: g.2.into(),
            price: aud(g.3),
            stock: stock(left),
        },
    );
    Ok(a.described(&ask, &format!("/sale/{id}"), g.1, g.2, main))
}
async fn yours(State(a): S, ask: Ask) -> Response {
    a.slow().await;
    if ask.patch { ask.answer().region("yours", &a.yours(&ask, "")).send() } else { a.page(&ask, "/yours", "Your bag", a.yours(&ask, "")) }
}
async fn set_bag(State(a): S, ask: Ask, b: Bytes) -> Response {
    a.slow().await;
    let mut refusal = String::new();
    for g in GOODS {
        let (mut w, want) = (a.world(), form(&b, g.0).parse::<u32>().unwrap_or(0));
        let bag = w.bags.entry(me(&ask).into()).or_default();
        let had = bag.insert(g.0.into(), want).unwrap_or(0);
        let left = w.stock[g.0] + had;
        if want > left {
            w.bags.get_mut(me(&ask)).unwrap().insert(g.0.into(), left);
            refusal = format!("There are {left} of the {} left, so that is what is in your bag.", g.1.to_lowercase())
        }
        w.stock.insert(g.0, left - want.min(left));
        drop(w);
        if want != had {
            a.shop.send(g.0)
        }
    }
    if ask.patch {
        ask.answer().region("yours", &a.yours(&ask, &refusal)).send()
    } else {
        Redirect::to(&format!("/sale/{}", if ask.query("at") == "bowl" { "bowl" } else { "mug" })).into_response()
    }
}

async fn chaos(State(a): S, ask: Ask, b: Bytes) -> Response {
    let n = |k: &str| form(&b, k).parse().unwrap_or(0);
    {
        let mut w = a.world();
        (w.delay, w.refuse, w.others, w.asked) = (n("delay"), n("refuse"), n("others"), 0);
    }
    let may = MAY.iter().find(|m| m.0 == form(&b, "may")).map_or("edit", |m| m.0);
    let back = ask
        .headers
        .get(header::REFERER)
        .and_then(|r| r.to_str().ok())
        .and_then(|r| r.splitn(4, '/').nth(3))
        .map_or("/board".into(), |p| format!("/{p}"));
    ([(header::SET_COOKIE, format!("may={may}; Path=/; SameSite=Lax"))], Redirect::to(&back)).into_response()
}
async fn others(a: Arc<App>) {
    let mut n = 0u32;
    loop {
        let rate = a.world().others;
        tokio::time::sleep(Duration::from_millis(if rate == 0 { 200 } else { 100 })).await;
        for _ in 0..if rate > 0 && rate < 10 { u32::from(n.is_multiple_of(10 / rate)) } else { rate / 10 } {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let pick = (n >> 8) as usize;
            let card = {
                let w = a.world();
                let l = &w.columns[pick % 3];
                l.get(pick % l.len().max(1)).map(|x| x.id)
            };
            if let Some(id) = card {
                let to = pick / 3 % 3;
                let mut w = a.world();
                if w.shift(id, Some(to)) {
                    a.board.send(Board::Placed(id, to, String::new()))
                }
            }
            let cells: Moved = {
                let mut w = a.world();
                (0..8)
                    .map(|k| {
                        let i = (pick / 7 + k * 31) % 240;
                        let c = &mut w.cells[i];
                        let by = (pick as i64 >> k) % 9 - 4;
                        c.up = by >= 0;
                        c.price += by;
                        c.version += 1;
                        i as u32
                    })
                    .collect()
            };
            a.desk.send(cells);
        }
        n = n.wrapping_add(1);
    }
}

pub fn routes(_: Surface) -> Router {
    let a = Arc::new(App {
        world: World::new().into(),
        board: Feed::new(512),
        thread: Feed::new(512),
        desk: Feed::new(512),
        shop: Feed::new(64),
        stock: Default::default(),
    });
    tokio::spawn(others(a.clone()));
    let mut app = Router::new()
        .route(
            "/board",
            get(|State(a): S, ask: Ask| async move {
                let main = a.board(&ask);
                a.page(&ask, "/board", "Board", main)
            })
            .post(add_card),
        )
        .route(
            "/board/live",
            get(|State(a): S, ask: Ask| async move {
                let here = Here::new(&a, me(&ask));
                a.board.stream(ask, move |ask, x| here.app.told(ask, x))
            }),
        )
        .route("/board/{id}", post(move_card))
        .route("/board/{id}/star", post(star))
        .route(
            "/thread",
            get(|State(a): S, ask: Ask| async move {
                let main = a.thread(&ask);
                a.page(&ask, "/thread", "Thread", main)
            })
            .post(say),
        )
        .route(
            "/thread/live",
            get(|State(a): S, ask: Ask| async move {
                let b = a.clone();
                a.thread.stream(ask, move |ask, (id, by)| {
                    let w = b.world();
                    let x = w.lines.iter().rfind(|x| x.id == *id)?;
                    let html = b.line(ask, x);
                    Some(ask.answer().by(by).put("lines", At::End, &html))
                })
            }),
        )
        .route(
            "/desk",
            get(|State(a): S, ask: Ask| async move {
                let at = a.desk.at();
                let main = {
                    let w = a.world();
                    ask.view(
                        "desk",
                        &DeskPage {
                            me: called(me(&ask)),
                            at,
                            worth: a.worth(&ask, &w),
                            cells: (0..w.cells.len()).map(|i| a.cell(&ask, &w, i)).collect(),
                        },
                    )
                };
                a.page(&ask, "/desk", "Desk", main)
            }),
        )
        .route(
            "/desk/live",
            get(|State(a): S, ask: Ask| async move {
                let b = a.clone();
                a.desk.stream(ask, move |ask, moved| {
                    let w = b.world();
                    Some(moved.iter().fold(ask.answer().words("worth", &ask.reader.money(&b.worth(ask, &w))), |p, i| {
                        p.region(&format!("cell-{i}"), &b.cell(ask, &w, *i as usize))
                    }))
                })
            }),
        )
        .route("/table", get(table).post(change))
        .route("/table/{id}/out", post(drop_row))
        .route("/sheet", get(sheet))
        .route("/sale/{id}", get(shop))
        .route(
            "/sale/live",
            get(|State(a): S, mut ask: Ask| async move {
                ask.reader = ask.surface.anyone();
                let b = a.clone();
                a.shop.stream(ask, move |ask, id| Some(ask.answer().words("stock", &stock(b.world().stock[id]))))
            }),
        )
        .route("/ledger", get(crate::ledger::page))
        .route("/ledger/more", get(crate::ledger::more))
        .route("/ledger/totals", get(crate::ledger::totals))
        .route("/stock", get(crate::stock::page))
        .route("/stock/{id}/{act}", post(crate::stock::change))
        .route("/yours", get(yours).post(set_bag))
        .route("/chaos", post(chaos));
    if std::env::var_os("SURFACE_TEST").is_some() {
        app = app
            .route("/truth", get(|State(a): S| async move { let w = a.world(); serde_json::json!({"columns": w.columns.iter().map(|c| c.iter().map(|x| x.id).collect::<Vec<_>>()).collect::<Vec<_>>(), "stars": w.columns.iter().flatten().filter(|x| x.stars.contains("ada")).map(|x| x.id).collect::<Vec<_>>(), "lines": w.lines.iter().map(|x| x.words.clone()).collect::<Vec<_>>(), "cells": w.cells.iter().map(|c| c.price).collect::<Vec<_>>(), "rows": w.rows.iter().map(|x| x.id).collect::<Vec<_>>(), "watching": a.board.watching() + a.thread.watching() + a.desk.watching() + a.shop.watching(), "now": Reader::now().0}).to_string() }));
    }
    app.layer(axum::middleware::from_fn(named)).with_state(a)
}
