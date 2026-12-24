//! What each site shows and how, kept apart from the sites themselves.
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub struct Note {
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub code: String,
}
#[derive(Deserialize)]
pub struct Stop {
    pub path: String,
    /** An address for a stop whose path is not one. */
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
    tours!["home", "workshop", "pressure", "workbench"]
        .into_iter()
        .map(|(n, t)| serde_json::from_str(&t.replace('`', "")).unwrap_or_else(|e| panic!("tour/{n}.json: {e}")))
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
/// The stop whose path is the longest start of this one. `*` stands for one step of a path.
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_nearest_stop_explains_a_page() {
        assert_eq!(stop("/").unwrap().0.site, "home");
        assert!(stop("/nothing/like/it").is_none());
        for t in TOURS.iter() {
            for s in &t.stops {
                for at in [&s.path.replace('*', "x"), s.opens()] {
                    assert_eq!(stop(at).unwrap().1.path, s.path, "{}", t.site);
                    assert!(!at.contains('*'))
                }
            }
        }
    }
}
