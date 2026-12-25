use crate::{
    engine::{Answers, Definition, Form, World},
    models::{Note, Treated},
};
use axum::body::Bytes;
use std::{collections::BTreeSet, sync::LazyLock};
use surface::{
    Fields,
    view::{Fault, Moment, reader::Reader},
};

const DAY: i64 = 24 * 60 * 60;
const FORMS: [(&str, &str); 2] =
    [("approval.json", include_str!("../forms/approval.json")), ("treatment.json", include_str!("../forms/treatment.json"))];
static DEFINITIONS: LazyLock<Vec<Definition>> =
    LazyLock::new(|| FORMS.map(|(_, s)| serde_json::from_str(s).expect("`check` reads every form definition")).into());

pub fn fields() -> Result<Fields, Vec<Fault>> {
    let (mut names, mut bad) = (vec![], vec![]);
    for (file, text) in FORMS {
        let file = format!("{}/forms/{file}", env!("CARGO_MANIFEST_DIR"));
        match Definition::read(&file, text, &Here) {
            Ok(d) => names.extend(d.names()),
            Err(f) => bad.extend(f),
        }
    }
    if bad.is_empty() { Ok([("job", names), ("missing", vec!["number".into(), "kept".into()])].into()) } else { Err(bad) }
}
pub fn definitions() -> &'static [Definition] {
    &DEFINITIONS
}

pub struct Here;
const CONSERVATORS: [(&str, &str, &str); 3] =
    [("heather", "Heather R.", "North window"), ("stuart", "Stuart T.", "Fume hood"), ("kylie", "Kylie A.", "Long table")];
impl World for Here {
    fn options(&self, source: &str) -> Vec<(String, String)> {
        if source == "conservators" { CONSERVATORS.iter().map(|p| (p.0.into(), p.1.into())).collect() } else { vec![] }
    }
    fn work(&self, by: &str, from: &str, and: &str) -> String {
        match by {
            "bench_of" => CONSERVATORS.iter().find(|p| p.0 == from).map_or("", |p| p.2).into(),
            "sum" => match (from.parse::<i64>(), and.parse::<i64>()) {
                (Err(_), Err(_)) => String::new(),
                (a, b) => (a.unwrap_or(0) + b.unwrap_or(0)).to_string(),
            },
            _ => String::new(),
        }
    }
    fn today(&self) -> String {
        today()
    }
    fn works(&self) -> &[&str] {
        &["bench_of", "sum"]
    }
}
pub fn today() -> String {
    Reader::new("en-AU", "Australia/Sydney", None, Reader::now()).today()
}

#[derive(Clone, Default)]
pub struct Piece {
    pub name: String,
    pub made: String,
    pub lender: String,
    pub number: String,
    pub kept: String,
}
#[derive(Clone, Default)]
pub struct Job {
    pub id: String,
    pub piece: Piece,
    pub saved: Answers,
    pub draft: Answers,
    pub sent: Option<(Moment, Answers)>,
    pub open: BTreeSet<String>,
    pub seen: BTreeSet<String>,
    pub notes: Vec<Note>,
    pub past: Vec<Treated>,
    pub files: Vec<Attached>,
}
#[derive(Clone)]
pub struct Attached {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub at: Moment,
    pub bytes: Bytes,
}
impl Job {
    pub fn forms(&self) -> Vec<Form<'_>> {
        definitions().iter().map(|def| Form { def, answers: &self.draft, world: &Here }).collect()
    }
    pub fn form(&self, id: &str) -> Option<Form<'_>> {
        self.forms().into_iter().find(|f| f.def.id == id)
    }
    pub fn locked(&self, form: &str) -> bool {
        self.sent.is_some() && !self.open.contains(form)
    }
}

pub fn start() -> Answers {
    let mut a = Answers::new();
    for d in definitions() {
        d.begin(&mut a, &Here)
    }
    a
}
pub fn jobs() -> Vec<Job> {
    let now = Reader::now();
    let ago = |days: i64| Moment(now.0 - days * DAY);
    let fresh = start();
    let one = |id: &str, name: &str, made: &str, lender: &str, number: &str, kept: &str, past: &[(&str, i64, &str)]| Job {
        id: id.into(),
        saved: fresh.clone(),
        draft: fresh.clone(),
        piece: Piece { name: name.into(), made: made.into(), lender: lender.into(), number: number.into(), kept: kept.into() },
        notes: vec![Note {
            id: "n1".into(),
            words: "Lift it from below. The handle has been glued before.".into(),
            by: "Heather R.".into(),
            at: ago(12),
        }],
        past: past
            .iter()
            .enumerate()
            .map(|(i, (what, days, by))| Treated { id: format!("t{i}"), what: what.to_string(), at: ago(*days), by: by.to_string() })
            .collect(),
        files: [("f1", "Loan letter.pdf", 12), ("f2", "Condition in 1998.pdf", 3)]
            .map(|(id, name, days)| Attached {
                id: id.into(),
                name: name.into(),
                kind: "application/pdf",
                at: ago(days),
                bytes: Bytes::from_static(b"%PDF-1.4\n%%EOF"),
            })
            .into(),
        ..Default::default()
    };
    vec![
        one(
            "j1",
            "Tin steamboat",
            "Made about 1910",
            "The Quayside Trust",
            "",
            "",
            &[("Key replaced", 402, "Stuart T."), ("Paint fixed along the hull", 1170, "Heather R."), ("Dusted", 3630, "Kylie A.")],
        ),
        one(
            "j2",
            "Sampler with a red house",
            "Stitched in 1836",
            "Wren family",
            "1931.42",
            "Store 2, drawer 14",
            &[("Backing removed", 210, "Kylie A.")],
        ),
        one("j3", "Paper theatre", "Printed in 1880", "Little Playhouse Museum", "1974.7", "", &[]),
    ]
}
