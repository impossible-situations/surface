use std::{path::PathBuf, time::Instant};
use surface::theme::{Offer, Theme, folder};
use surface::view::{Moment, reader::Reader};

fn reader() -> Reader {
    Reader::new("en-AU", "Australia/Sydney", None, Moment(1_798_000_000))
}
fn root() -> PathBuf {
    env!("CARGO_MANIFEST_DIR").into()
}
fn own() -> Vec<(String, String)> {
    folder(root().join("themes/harbour").to_str().unwrap()).unwrap()
}
fn read(own: Vec<(String, String)>) -> Result<Theme, String> {
    Theme::read(&Offer { parts: vec![surface_kit::KIT.at.into()], ..Default::default() }, own, "product")
        .map_err(|f| f.iter().map(|x| format!("{x}\n")).collect())
}
fn with(file: &str, a: &str, b: &str) -> Vec<(String, String)> {
    let mut own = own();
    let t = &mut own.iter_mut().find(|x| x.0 == file).unwrap().1;
    assert!(t.contains(a), "{a}");
    *t = t.replacen(a, b, 1);
    own
}
fn refused(own: Vec<(String, String)>, why: &str) {
    let e = read(own).err().expect(why);
    assert!(e.contains(why), "{e}")
}
fn data() -> serde_json::Value {
    serde_json::from_str::<Vec<_>>(&std::fs::read_to_string(root().join("themes/harbour/data.json")).unwrap()).unwrap().remove(0)
}

#[test]
fn a_theme_answers_in_both_forms() {
    let (t, d) = (read(own()).unwrap(), data());
    assert!(t.holds(&d));
    let (html, text) = (t.page(&d, &reader()).unwrap(), t.markdown(&d, &reader()).unwrap().unwrap());
    assert!(html.contains("Tide mug") && html.contains("Only a few left"), "{html}");
    assert!(text.contains("was $54.00\n\nOnly a few left.\n\nStoneware"), "{text}");
}

#[test]
fn a_theme_cannot_do_what_only_code_may() {
    let mut own_script = own();
    own_script.push(("x.ts".into(), "alert(1)".into()));
    refused(own_script, "cannot bring a script");
    refused(with("tokens.json", "\"0\"", "\"0; } body { display: none\""), "holds more than a value");
    refused(with("tokens.json", "\"hue\"", "\"hew\""), "there is no token `hew`");
    refused(with("product.view.html", "<h1 class=\"name\">", "<h1 class=\"name\" onclick=\"x\">"), "handler");
    refused(with("product.view.html", "{product.about}", "{product.secret}"), "has no field `secret`");
    refused(with("product.css", ".name {", ".words button { color: var(--ink); }\n.name {"), "button");
}

#[test]
fn both_forms_must_cover_the_same_cases() {
    refused(
        with("product.view.md", "<group if=\"product.stock == 'out'\">Sold out.</group>", ""),
        "has a case for `product.stock` being `out`",
    )
}

#[test]
fn a_theme_cannot_hold_the_server() {
    let four = with(
        "product.view.html",
        "<h2>What people say</h2>",
        "<h2>What people say</h2><group each=\"a in reviews\"><group each=\"b in reviews\"><group each=\"c in reviews\"><i>{c.said}</i></group></group></group>",
    );
    let (t, mut d) = (read(four).unwrap(), data());
    let one = d["reviews"][0].clone();
    d["reviews"] = (0..400)
        .map(|i| {
            let mut r = one.clone();
            r["id"] = i.to_string().into();
            r
        })
        .collect();
    let at = Instant::now();
    assert!(t.page(&d, &reader()).is_err());
    assert!(at.elapsed().as_millis() < 1000, "{:?}", at.elapsed());
}
