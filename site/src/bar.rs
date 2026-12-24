//! The bar over every site. It is a surface of its own, so nothing it needs is counted in the page it stands on.
use crate::tour::{TOURS, site, stop};
use axum::{Router, extract::Query, routing::get};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use surface::{App, Ask, Frame, Model, Surface, page};

#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Place {
    pub name: String,
    pub about: String,
    pub href: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Dock {
    pub site: String,
    pub sites: Vec<Place>,
    pub notes: String,
    pub own: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Note {
    pub title: String,
    pub text: String,
    pub code: String,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Page {
    pub name: String,
    pub href: String,
    pub here: bool,
}
#[derive(Model, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Notes {
    pub site: String,
    pub pages: Vec<Page>,
    pub unlocks: Vec<String>,
    pub name: String,
    pub about: String,
    pub notes: Vec<Note>,
    pub from: String,
}

const NOTES: &str = "/tour/notes";

pub fn app() -> App {
    App::new(concat!(env!("CARGO_MANIFEST_DIR"), "/bar"), 0, vec![page::<Dock>("dock").shared(), page::<Notes>("notes").shared()], |_| {
        Router::new().route(
            NOTES,
            get(|Query(q): Query<HashMap<String, String>>, ask: Ask| async move {
                let shown = stop(q.get("of").map_or("", |p| p)).map_or_else(
                    || Notes { name: "This page".into(), about: "Nothing is written about it yet.".into(), ..Default::default() },
                    |(t, s)| Notes {
                        site: t.name.clone(),
                        unlocks: t.unlocks.clone(),
                        pages: t
                            .stops
                            .iter()
                            .map(|x| Page { name: x.name.clone(), href: x.opens().into(), here: x.path == s.path })
                            .collect(),
                        name: s.name.clone(),
                        about: s.about.clone(),
                        from: t.from.clone(),
                        notes: s
                            .notes
                            .iter()
                            .map(|n| Note { title: n.title.clone(), text: n.text.clone(), code: n.code.clone() })
                            .collect(),
                    },
                );
                ask.answer().region("dock-notes", &ask.view("notes", &shown)).send()
            }),
        )
    })
}

pub fn frame(all: &[(&'static str, Surface)]) -> impl Fn(&Ask) -> Frame + Send + Sync + use<> {
    let bar = all.iter().find(|s| s.0 == "bar").expect("main adds the bar").1.clone();
    let names: Vec<_> = all.iter().map(|(n, s)| (*n, s.clone())).collect();
    move |ask| {
        let name = names.iter().find(|(_, s)| s.is(&ask.surface)).map_or("", |n| n.0);
        let files = bar.files();
        let dock = Dock {
            site: site(name).map_or(String::new(), |t| t.name.clone()),
            notes: NOTES.into(),
            own: files.iter().filter(|(n, _)| *n != "patch.js").map(|(_, f)| f.clone()).collect::<Vec<_>>().join(" "),
            sites: TOURS.iter().map(|t| Place { name: t.name.clone(), about: t.about.clone(), href: t.href.clone() }).collect(),
        };
        Frame {
            head: format!("<link rel=\"stylesheet\" href=\"/assets/{}\">", files["app.css"]),
            body: bar.view("dock", &dock, &bar.anyone()).to_string(),
        }
    }
}
