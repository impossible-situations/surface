mod goods;
mod models;
mod serve;
mod sessions;

use axum::{Router, response::Redirect, routing::get};
use models::*;
use surface::{App, page};
use surface_kit::KIT;

pub fn app() -> App {
    let pages = vec![
        page::<Outer>("outer").shared(),
        page::<Top>("top").shared(),
        page::<Shelf>("shelf").shared(),
        page::<Product>("product").shared(),
        page::<Yours>("yours"),
        page::<YourPrice>("your-price"),
        page::<Bag>("bag"),
        page::<Account>("account"),
        page::<BagPage>("bag-page"),
        page::<AccountPage>("account-page"),
        page::<Missing>("missing").shared(),
    ];
    App::new(env!("CARGO_MANIFEST_DIR"), 4412, pages, serve::routes)
        .library(KIT)
        .alone(Router::new().route("/", get(|| async { Redirect::to("/shop") })))
}
