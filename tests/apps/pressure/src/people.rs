//! Who is looking. Each browser is given a name the first time it asks for something, and keeps it.
use axum::{
    extract::Request,
    http::{HeaderValue, header},
    middleware::Next,
    response::Response,
};
use std::{collections::hash_map::RandomState, hash::BuildHasher, sync::Arc};
use surface::Ask;

const KINDS: [&str; 32] = [
    "amber", "azure", "bold", "brave", "breezy", "bright", "calm", "clever", "coral", "cosy", "crimson", "dapper", "dusty", "eager",
    "gentle", "golden", "hazel", "indigo", "ivory", "jolly", "lucky", "mellow", "merry", "misty", "nimble", "olive", "quiet", "rosy",
    "silver", "sunny", "violet", "witty",
];
const ANIMALS: [&str; 32] = [
    "badger", "bilby", "bison", "crane", "dingo", "dolphin", "emu", "falcon", "ferret", "finch", "fox", "gecko", "heron", "ibis", "jackal",
    "koala", "lemur", "llama", "lynx", "magpie", "marten", "newt", "numbat", "ocelot", "otter", "panda", "possum", "puffin", "quokka",
    "seal", "wombat", "wren",
];
pub const MAY: [(&str, &str); 3] = [("edit", "Edit"), ("read", "Only read"), ("costs", "Edit, and see costs")];

fn invent() -> String {
    let n = RandomState::new().hash_one(0) as usize;
    format!("{}-{}", KINDS[n % 32], ANIMALS[n / 32 % 32])
}
fn fits(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Empty on a page that is the same for everyone.
pub fn me(ask: &Ask) -> &str {
    Some(ask.cookie("name")).filter(|n| fits(n)).unwrap_or("")
}
pub fn may(ask: &Ask) -> &str {
    MAY.iter().map(|m| m.0).find(|m| *m == ask.cookie("may")).unwrap_or("edit")
}
pub fn called(id: &str) -> String {
    id.split('-')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub async fn named(mut r: Request, next: Next) -> Response {
    // One copy of a shared page is kept for everyone, and a name sent with it would be everyone's.
    let shared = r.uri().path().starts_with("/sale");
    let Some(mut ask) = r.extensions().get::<Ask>().cloned().filter(|a| !shared && me(a).is_empty()) else { return next.run(r).await };
    let name = invent();
    let had = ask
        .headers
        .get(header::COOKIE)
        .and_then(|c| c.to_str().ok())
        .unwrap_or("")
        .split("; ")
        .filter(|c| !c.is_empty() && !c.starts_with("name="));
    let cookies = had.chain([&*format!("name={name}")]).collect::<Vec<_>>().join("; ");
    if let Ok(v) = HeaderValue::from_str(&cookies) {
        Arc::make_mut(&mut ask.headers).insert(header::COOKIE, v);
    }
    r.extensions_mut().insert(ask);
    let mut a = next.run(r).await;
    if let Ok(v) = HeaderValue::from_str(&format!("name={name}; Path=/; Max-Age=2592000; HttpOnly; SameSite=Lax")) {
        a.headers_mut().append(header::SET_COOKIE, v);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_fits_and_reads_as_one() {
        for _ in 0..200 {
            assert!(fits(&invent()))
        }
        assert_eq!(called("amber-otter"), "Amber Otter");
        for bad in ["", "Amber", "a b", "<b>", "é", &"a".repeat(33)] {
            assert!(!fits(bad), "{bad}")
        }
    }
    #[test]
    fn people_are_rarely_given_the_same_name() {
        let names: std::collections::HashSet<_> = (0..200).map(|_| invent()).collect();
        assert!(names.len() > 150, "{}", names.len());
    }
}
