mod data;
mod models;
mod serve;

use axum::{Router, response::Redirect, routing::get};
use models::*;
use surface::{App, page};
use surface_kit::{BLOCKS, KIT};

pub fn app() -> App {
    App::new(
        env!("CARGO_MANIFEST_DIR"),
        4400,
        vec![
            page::<Outer>("outer"),
            page::<Sidebar>("sidebar"),
            page::<Palette>("palette"),
            page::<ServicesPage>("services"),
            page::<Service>("row-menu"),
            page::<Service>("release-row"),
            page::<FindingsPage>("findings"),
            page::<PartsPage>("parts"),
            page::<People>("people"),
            page::<Person>("person"),
            page::<ClientPage>("client"),
            page::<ShipPage>("ship"),
            page::<ShipPage>("ship-live"),
            page::<RolloutPage>("rollout"),
        ],
        serve::routes,
    )
    .library(KIT)
    .library(BLOCKS)
    .alone(Router::new().route("/", get(|| async { Redirect::to("/services") })))
}
