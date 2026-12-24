mod data;
mod engine;
mod models;
mod panels;
mod registry;
mod serve;

use axum::{Router, response::Redirect, routing::get};
use models::*;
use surface::{App, page};
use surface_kit::{BLOCKS, KIT};

pub fn app() -> App {
    let pages = vec![
        page::<Outer>("outer"),
        page::<Bench>("bench"),
        page::<JobPage>("job"),
        page::<Alerts>("alerts"),
        page::<Estimate>("estimate"),
        page::<Notes>("notes"),
        page::<Past>("past"),
        page::<Profile>("profile"),
        page::<Files>("files"),
        page::<LookAgain>("look-again"),
        page::<Print>("print"),
        page::<Missing>("missing"),
    ];
    App::new(env!("CARGO_MANIFEST_DIR"), 4411, pages, serve::routes)
        .library(KIT)
        .library(BLOCKS)
        .forms(data::fields)
        .alone(Router::new().route("/", get(|| async { Redirect::to("/jobs") })))
}
