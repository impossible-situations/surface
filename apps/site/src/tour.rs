use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use surface::Model;

#[derive(Model, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub code: String,
}
#[derive(Deserialize)]
pub struct Stop {
    pub path: String,
    #[serde(default)]
    pub href: String,
    pub name: String,
    pub about: String,
    pub notes: Vec<Note>,
}
#[derive(Deserialize)]
pub struct Tour {
    pub site: String,
    pub name: String,
    pub about: String,
    pub href: String,
    pub from: String,
    #[serde(default)]
    pub unlocks: Vec<String>,
    pub stops: Vec<Stop>,
}

macro_rules! tours { ($($n:literal),+ $(,)?) => { [$(($n, include_str!(concat!("../tour/", $n, ".json")))),+] } }
pub static TOURS: LazyLock<Vec<Tour>> = LazyLock::new(|| {
    tours!["home", "kit", "storefront", "workshop", "seating"]
        .into_iter()
        .map(|(n, t)| serde_json::from_str(t).unwrap_or_else(|e| panic!("tour/{n}.json: {e}")))
        .collect()
});

impl Stop {
    pub fn opens(&self) -> &str {
        if self.href.is_empty() { &self.path } else { &self.href }
    }
}
pub fn site(name: &str) -> Option<&'static Tour> {
    TOURS.iter().find(|t| t.site == name)
}
pub fn stop(path: &str) -> Option<(&'static Tour, &'static Stop)> {
    let steps = |p: &str| p.split('/').filter(|s| !s.is_empty()).map(String::from).collect::<Vec<_>>();
    let at = steps(path);
    TOURS
        .iter()
        .flat_map(|t| t.stops.iter().map(move |s| (t, s)))
        .filter(|(_, s)| {
            let of = steps(&s.path);
            of.len() <= at.len() && (!of.is_empty() || at.is_empty()) && of.iter().zip(&at).all(|(a, b)| a == "*" || a == b)
        })
        .max_by_key(|(_, s)| (steps(&s.path).len(), s.path.matches('*').count() == 0))
}
