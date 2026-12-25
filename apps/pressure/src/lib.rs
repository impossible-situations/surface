mod ledger;
mod models;
mod people;
mod serve;
mod stock;
mod world;

use axum::{Router, response::Redirect, routing::get};
use models::*;
use surface::{App, page};
use surface_kit::{BLOCKS, KIT};

pub fn app() -> App {
    let app = App::new(
        env!("CARGO_MANIFEST_DIR"),
        4404,
        vec![
            page::<Outer>("outer"),
            page::<Sidebar>("sidebar"),
            page::<BoardPage>("board"),
            page::<Card>("card"),
            page::<ThreadPage>("thread"),
            page::<Line>("line"),
            page::<DeskPage>("desk"),
            page::<Cell>("cell"),
            page::<TablePage>("table"),
            page::<Row>("row"),
            page::<SheetPage>("sheet"),
            page::<SalePage>("sale"),
            page::<Yours>("yours"),
            page::<LedgerPage>("ledger"),
            page::<Entry>("entry"),
            page::<Next>("next"),
            page::<Totals>("totals"),
            page::<StockPage>("stock"),
            page::<Goods>("goods"),
            page::<Goods>("picked"),
            page::<Moves>("moves"),
        ],
        serve::routes,
    )
    .library(KIT)
    .library(BLOCKS)
    .changes(stock::changes())
    .alone(Router::new().route("/", get(|| async { Redirect::to("/board") })));
    match std::env::var("SURFACE_KEY") {
        Ok(k) => app.outline_key(k),
        Err(_) => app,
    }
}
