//! Stock that several people take from at once, kept here or in a database that several copies of this program share.
use crate::{
    models::*,
    people::{called, may, me},
    serve::{App, S},
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use std::{fmt::Display, sync::Mutex};
use surface::view::{Moment, reader::Reader};
use surface::{Ask, Changes, http::Document};
use surface_postgres::{Postgres, SCHEMA};
use tokio::sync::OnceCell;
use tokio_postgres::{Client, NoTls};

const NAMES: [&str; 12] = [
    "Tide mug",
    "Harbour mug",
    "Linen towel",
    "Beeswax candle",
    "Oak board",
    "Salt cellar",
    "Tea strainer",
    "Enamel bowl",
    "Wool throw",
    "Brass hook",
    "Clay vase",
    "Cork mat",
];
const FULL: i32 = 40;
const TABLES: &str = "create table if not exists goods (id int primary key, count int not null check (count >= 0));
create table if not exists taken (who text, id int, count int not null, primary key (who, id));
create table if not exists moves (id bigint generated always as identity primary key, who text not null, good int not null, came_back boolean not null, at timestamptz not null default now());";

pub enum Failed {
    None,
    Down,
}
impl IntoResponse for Failed {
    fn into_response(self) -> Response {
        surface::later(move |ask| match self {
            Failed::None => ask.answer().toast("There are none left.").refused().send(),
            Failed::Down => {
                let mut r = ask.answer().toast("The stock did not answer. Try again.").send();
                *r.status_mut() = StatusCode::BAD_GATEWAY;
                r
            }
        })
    }
}
fn down(e: impl Display) -> Failed {
    eprintln!("the stock did not answer: {e}");
    Failed::Down
}

#[derive(Default)]
pub struct Here {
    goods: Vec<i32>,
    taken: Vec<(String, usize)>,
    moves: Vec<(i64, String, usize, bool, i64)>,
}
pub enum Stock {
    Here(Mutex<Here>),
    Database(String, OnceCell<Client>),
}

pub fn url() -> Option<String> {
    std::env::var("STOCK_DATABASE").ok()
}
/// With a database, any copy of this program may be the one that changes it.
pub fn changes() -> Changes {
    url().map_or_else(Changes::alone, |u| Changes::from(Postgres::new(&u, NoTls).unwrap_or_else(|e| panic!("STOCK_DATABASE: {e}"))))
}

impl Default for Stock {
    fn default() -> Stock {
        url().map_or_else(
            || Stock::Here(Here { goods: vec![FULL; NAMES.len()], ..Default::default() }.into()),
            |u| Stock::Database(u, OnceCell::new()),
        )
    }
}
impl Stock {
    async fn client(&self) -> Result<Option<&Client>, Failed> {
        let Stock::Database(url, c) = self else { return Ok(None) };
        c.get_or_try_init(|| async {
            let (c, on) = tokio_postgres::connect(url, NoTls).await?;
            tokio::spawn(on);
            // Copies start together, and two that make a table at once would both fail.
            c.batch_execute(&format!("begin; select pg_advisory_xact_lock(4404); {SCHEMA} {TABLES} insert into goods select n, {FULL} from generate_series(0, {}) n on conflict do nothing; commit", NAMES.len() - 1)).await?;
            Ok::<_, tokio_postgres::Error>(c)
        }).await.map(Some).map_err(down)
    }
    fn here(&self) -> std::sync::MutexGuard<'_, Here> {
        let Stock::Here(h) = self else { unreachable!("it has a client") };
        h.lock().unwrap()
    }

    async fn goods(&self) -> Result<Vec<Good>, Failed> {
        let left: Vec<(usize, i32)> = match self.client().await? {
            None => self.here().goods.iter().copied().enumerate().collect(),
            Some(c) => c
                .query("select id, count from goods order by id", &[])
                .await
                .map_err(down)?
                .iter()
                .map(|r| (r.get::<_, i32>(0) as usize, r.get(1)))
                .collect(),
        };
        Ok(left.into_iter().map(|(i, n)| Good { id: i.to_string(), name: NAMES[i].into(), left: n as u32 }).collect())
    }
    async fn picked(&self, who: &str) -> Result<Vec<Good>, Failed> {
        let mine: Vec<(usize, i64)> = match self.client().await? {
            None => {
                let h = self.here();
                (0..NAMES.len())
                    .map(|i| (i, h.taken.iter().filter(|t| t.0 == who && t.1 == i).count() as i64))
                    .filter(|x| x.1 > 0)
                    .collect()
            }
            Some(c) => c
                .query("select id, count::bigint from taken where who = $1 and count > 0 order by id", &[&who])
                .await
                .map_err(down)?
                .iter()
                .map(|r| (r.get::<_, i32>(0) as usize, r.get(1)))
                .collect(),
        };
        Ok(mine.into_iter().map(|(i, n)| Good { id: i.to_string(), name: NAMES[i].into(), left: n as u32 }).collect())
    }
    async fn moves(&self) -> Result<Vec<Move>, Failed> {
        let last: Vec<(i64, String, usize, bool, i64)> = match self.client().await? {
            None => self.here().moves.iter().rev().take(8).cloned().collect(),
            Some(c) => c
                .query("select id, who, good, came_back, extract(epoch from at)::bigint from moves order by id desc limit 8", &[])
                .await
                .map_err(down)?
                .iter()
                .map(|r| (r.get(0), r.get(1), r.get::<_, i32>(2) as usize, r.get(3), r.get(4)))
                .collect(),
        };
        Ok(last
            .into_iter()
            .map(|(id, who, i, back, at)| Move {
                id: id.to_string(),
                who: called(&who),
                words: format!("{} {}", if back { "put back" } else { "took" }, NAMES[i].to_lowercase()),
                at: Moment(at),
            })
            .collect())
    }
    async fn change(&self, who: &str, i: usize, back: bool) -> Result<(), Failed> {
        if i >= NAMES.len() {
            return Err(Failed::None);
        }
        let by: i32 = if back { 1 } else { -1 };
        let Some(c) = self.client().await? else {
            let mut h = self.here();
            if back {
                let at = h.taken.iter().position(|t| t.0 == who && t.1 == i).ok_or(Failed::None)?;
                h.taken.remove(at);
            } else if h.goods[i] == 0 {
                return Err(Failed::None);
            } else {
                h.taken.push((who.into(), i))
            }
            h.goods[i] += by;
            let id = h.moves.len() as i64;
            h.moves.push((id, who.into(), i, back, Reader::now().0));
            return Ok(());
        };
        let changed = c.query_opt("with mine as (insert into taken (who, id, count) select $1, $2, 1 where $3 < 0 and exists (select from goods where id = $2 and count > 0 for update) on conflict (who, id) do update set count = taken.count + 1 returning id),
            back as (update taken set count = count - 1 where who = $1 and id = $2 and $3 > 0 and count > 0 returning id),
            done as (update goods set count = count + $3 where id in (select id from mine union all select id from back) returning id),
            told as (insert into moves (who, good, came_back) select $1, id, $3 > 0 from done returning id)
            select surface_changed('goods', 'moves', 'picked/' || $1) from told", &[&who, &(i as i32), &by]).await.map_err(down)?;
        changed.map(|_| ()).ok_or(Failed::None)
    }
}

impl App {
    async fn stock(&self, ask: &Ask) -> Result<Response, Failed> {
        let s = &self.stock;
        ask.show(Document { title: "Stock".into(), body: ask.view("outer", &Outer {}).to_string(), ..Default::default() })
            .part_of("sidebar", ("/stock", may(ask), self.setting()), async || Ok(self.sidebar(ask, "/stock")))
            .frame("main", me(ask), |p| {
                ask.view("stock", &StockPage { me: called(me(ask)), goods: p.of("goods"), picked: p.of("picked"), moves: p.of("moves") })
            })
            .part_of("goods", (), async || {
                Ok(ask.view("goods", &Goods { rows: (*ask.read("goods").told("goods").shared().get(|| s.goods()).await?).clone() }))
            })
            .shared()
            .part_of("picked", (), async || {
                Ok(ask.view(
                    "picked",
                    &Goods { rows: (*ask.read("picked").told(format!("picked/{}", me(ask))).get(|| s.picked(me(ask))).await?).clone() },
                ))
            })
            .part_of("moves", (), async || {
                Ok(ask.view("moves", &Moves { rows: (*ask.read("moves").told("moves").shared().get(|| s.moves()).await?).clone() }))
            })
            .shared()
            .live()
            .send()
            .await
    }
}
fn known(ask: Ask) -> Ask {
    let who = me(&ask).to_string();
    ask.known_as(who)
}
pub async fn page(State(a): S, ask: Ask) -> Result<Response, Failed> {
    a.stock(&known(ask)).await
}
pub async fn change(State(a): S, ask: Ask, Path((id, act)): Path<(usize, String)>) -> Result<Response, Failed> {
    let ask = known(ask);
    a.stock.change(me(&ask), id, act == "return").await?;
    // For the test that a change nobody announces is caught.
    if cfg!(debug_assertions) && std::env::var_os("STOCK_QUIET").is_some() {
        return Ok(ask.answer().again("/stock").await);
    }
    ask.changed(["goods", "moves", &format!("picked/{}", me(&ask))]).await;
    Ok(ask.answer().again("/stock").await)
}
