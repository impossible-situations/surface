mod models;
mod room;
mod serve;

use axum::{Router, response::Redirect, routing::get};
use models::*;
use surface::{App, page};
use surface_kit::KIT;

pub fn app() -> App {
    let pages = vec![page::<Outer>("outer"), page::<Plan>("plan"), page::<Seat>("seat"), page::<Here>("here"), page::<Pointer>("pointer")];
    App::new(env!("CARGO_MANIFEST_DIR"), 4413, pages, serve::routes)
        .library(KIT)
        .alone(Router::new().route("/", get(|| async { Redirect::to("/supper") })))
}
