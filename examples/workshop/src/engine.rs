use crate::models::{Choice, FormView, Input, Kind, Question, Row, Section, Standing};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use surface::view::{Fault, Pos, near};

/// Every answer by its full name, such as `treatment.plan.r1.task`. A repeated section lists its rows under `treatment.plan`.
pub type Answers = BTreeMap<String, Vec<String>>;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum When {
    Equals { field: String, value: String },
    AtLeast { field: String, value: f64 },
    And { all: Vec<When> },
    Not { it: Box<When> },
}
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Type {
    Text,
    Number,
    Date,
    Area,
    Pick,
    One,
    Many,
    Tick,
    Worked,
    Sign,
}
#[derive(Deserialize)]
pub struct Work {
    #[serde(rename = "fn")]
    by: String,
    from: String,
    #[serde(default)]
    and: String,
}
#[derive(Deserialize)]
pub struct Field {
    id: String,
    label: String,
    #[serde(rename = "type")]
    kind: Type,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    hint: String,
    #[serde(default)]
    default: String,
    #[serde(default)]
    options: Vec<(String, String)>,
    #[serde(default)]
    source: String,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    work: Option<Work>,
    when: Option<When>,
}
#[derive(Deserialize)]
pub struct Repeat {
    min: usize,
    max: usize,
    add: String,
    one: String,
}
#[derive(Deserialize)]
pub struct Block {
    id: String,
    label: String,
    fields: Vec<String>,
    when: Option<When>,
    repeat: Option<Repeat>,
}
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Warning,
    Critical,
}
#[derive(Deserialize)]
pub struct Alert {
    pub id: String,
    pub level: Level,
    pub title: String,
    pub words: String,
    #[serde(default)]
    pub ask: bool,
    when: When,
}
#[derive(Deserialize)]
pub struct Definition {
    pub id: String,
    pub title: String,
    fields: Vec<Field>,
    sections: Vec<Block>,
    alerts: Vec<Alert>,
}

/// What a definition can ask the app for by name.
pub trait World {
    fn options(&self, source: &str) -> Vec<(String, String)>;
    fn work(&self, by: &str, from: &str, and: &str) -> String;
    fn today(&self) -> String;
    fn works(&self) -> &[&str];
}

pub struct Form<'a> {
    pub def: &'a Definition,
    pub answers: &'a Answers,
    pub world: &'a dyn World,
}

impl When {
    fn each<'a>(&'a self, f: &mut dyn FnMut(&'a str, Option<&'a str>)) {
        match self {
            When::Equals { field, value } => f(field, Some(value)),
            When::AtLeast { field, .. } => f(field, None),
            When::And { all } => all.iter().for_each(|w| w.each(f)),
            When::Not { it } => it.each(f),
        }
    }
}

impl Definition {
    /// Reads a definition and proves that everything it names is there.
    pub fn read(file: &str, text: &str, world: &dyn World) -> Result<Definition, Vec<Fault>> {
        let fault = |pos, words: String, help| Fault::new(file, pos, "form", words, help);
        let d: Definition =
            serde_json::from_str(text).map_err(|e| vec![fault(Pos { line: e.line(), col: e.column() }, e.to_string(), None)])?;
        let place = |owner: &str, word: &str| {
            let from = text.find(&format!("\"id\": \"{owner}\"")).unwrap_or(0);
            let at = from + text[from..].find(&format!("\"{word}\"")).unwrap_or(0);
            Pos { line: text[..at].matches('\n').count() + 1, col: text[..at].chars().rev().take_while(|c| *c != '\n').count() + 1 }
        };
        let mut bad = vec![];
        let ids: Vec<&String> = d.fields.iter().map(|f| &f.id).collect();
        let has = |owner: &str, n: &str, bad: &mut Vec<Fault>| {
            let ok = ids.iter().any(|i| *i == n);
            if !ok {
                bad.push(fault(
                    place(owner, n),
                    format!("`{owner}` names `{n}`, and there is no such field"),
                    near(n, ids.iter().copied()).map(|h| format!("did you mean `{h}`?")),
                ))
            }
            ok
        };
        let when = |owner: &str, w: &When, bad: &mut Vec<Fault>| {
            w.each(&mut |field, value| {
                if !has(owner, field, bad) {
                    return;
                }
                let f = d.field(field);
                let values: Vec<&String> = f.options.iter().map(|o| &o.0).collect();
                if let Some(v) = value
                    && !values.is_empty()
                    && !values.iter().any(|o| *o == v)
                {
                    bad.push(fault(
                        place(owner, v),
                        format!("`{owner}` waits for `{field}` to be `{v}`, which it never is"),
                        Some(format!("it is one of {}", f.options.iter().map(|o| o.0.as_str()).collect::<Vec<_>>().join(", "))),
                    ))
                }
            })
        };
        for (i, f) in d.fields.iter().enumerate() {
            let mut say = |word: &str, words: String| bad.push(fault(place(&f.id, word), words, None));
            if d.fields[..i].iter().any(|g| g.id == f.id) {
                say(&f.id, format!("two fields are called `{}`", f.id))
            }
            if !d.sections.iter().any(|s| s.fields.contains(&f.id)) {
                say(&f.id, format!("no section asks `{}`, so nobody can answer it", f.id))
            }
            if matches!(f.kind, Type::Pick | Type::One | Type::Many) && f.options.is_empty() && f.source.is_empty() {
                say(&f.id, format!("`{}` offers nothing to choose from", f.id))
            }
            if !f.source.is_empty() && world.options(&f.source).is_empty() {
                say(&f.source, format!("there is no list called `{}`", f.source))
            }
            if let Some(w) = &f.work
                && !world.works().contains(&w.by.as_str())
            {
                say(&w.by, format!("there is no function called `{}`", w.by))
            }
            if (f.kind == Type::Worked) != f.work.is_some() {
                say(&f.id, format!("`{}` has to be of the type `worked` and say how, or neither", f.id))
            }
            if let Some(w) = &f.when {
                when(&f.id, w, &mut bad)
            }
        }
        for s in &d.sections {
            if let Some(w) = &s.when {
                when(&s.id, w, &mut bad)
            }
            if let Some(r) = &s.repeat
                && r.min > r.max
            {
                bad.push(fault(place(&s.id, "repeat"), format!("`{}` needs at least {} and allows {}", s.id, r.min, r.max), None))
            }
        }
        for a in &d.alerts {
            when(&a.id, &a.when, &mut bad)
        }
        for (owner, n) in d.sections.iter().flat_map(|s| s.fields.iter().map(|n| (&s.id, n))).chain(
            d.fields
                .iter()
                .filter_map(|f| f.work.as_ref().map(|w| (&f.id, w)))
                .flat_map(|(id, w)| [&w.from, &w.and].into_iter().filter(|n| !n.is_empty()).map(move |n| (id, n))),
        ) {
            has(owner, n, &mut bad);
        }
        if bad.is_empty() { Ok(d) } else { Err(bad) }
    }
    /// Every name an open page can send, and with it each choice, so taking one away is noticed too.
    pub fn names(&self) -> Vec<String> {
        let mut out = BTreeSet::new();
        for s in &self.sections {
            if s.repeat.is_some() {
                out.insert(format!("{}.{}", self.id, s.id));
            }
            for f in s.fields.iter().map(|f| self.field(f)).filter(|f| f.work.is_none()) {
                let n = name(self, s, "*", f);
                out.extend(f.options.iter().map(|o| format!("{n}={}", o.0)));
                out.insert(n);
            }
        }
        out.into_iter().collect()
    }
    fn field(&self, id: &str) -> &Field {
        self.fields.iter().find(|f| f.id == id).unwrap_or_else(|| panic!("{} has no field {id}", self.id))
    }
    fn starts(&self, s: &Block, row: &str, a: &mut Answers, world: &dyn World) {
        for f in s.fields.iter().map(|f| self.field(f)).filter(|f| !f.default.is_empty()) {
            a.entry(name(self, s, row, f)).or_insert_with(|| vec![if f.default == "$today" { world.today() } else { f.default.clone() }]);
        }
    }
    /// The answers a new form begins with.
    pub fn begin(&self, a: &mut Answers, world: &dyn World) {
        for s in &self.sections {
            match &s.repeat {
                Some(r) => {
                    for _ in 0..r.min {
                        self.add(&s.id, a, world)
                    }
                }
                None => self.starts(s, "", a, world),
            }
        }
    }
    pub fn add(&self, section: &str, a: &mut Answers, world: &dyn World) {
        let Some((s, r)) = self.sections.iter().find(|s| s.id == section).and_then(|s| Some((s, s.repeat.as_ref()?))) else { return };
        let rows = a.entry(format!("{}.{section}", self.id)).or_default();
        if rows.len() >= r.max {
            return;
        }
        let next = rows.iter().filter_map(|k| k[1..].parse::<u32>().ok()).max().unwrap_or(0) + 1;
        rows.push(format!("r{next}"));
        self.starts(s, &format!("r{next}"), a, world);
    }
    pub fn drop(&self, section: &str, row: &str, a: &mut Answers) {
        let Some(r) = self.sections.iter().find(|s| s.id == section).and_then(|s| s.repeat.as_ref()) else { return };
        let list = format!("{}.{section}", self.id);
        if a.get(&list).is_none_or(|l| l.len() <= r.min) {
            return;
        }
        if let Some(rows) = a.get_mut(&list) {
            rows.retain(|k| k != row)
        }
        a.retain(|k, _| !k.starts_with(&format!("{list}.{row}.")));
    }
}
fn name(d: &Definition, s: &Block, row: &str, f: &Field) -> String {
    if s.repeat.is_some() { format!("{}.{}.{row}.{}", d.id, s.id, f.id) } else { format!("{}.{}", d.id, f.id) }
}

impl Form<'_> {
    fn raw(&self, n: &str) -> &str {
        self.answers.get(n).and_then(|v| v.first()).map_or("", |v| v.trim())
    }
    pub fn get(&self, id: &str) -> String {
        match &self.def.field(id).work {
            Some(w) => self.world.work(&w.by, &self.get(&w.from), &if w.and.is_empty() { String::new() } else { self.get(&w.and) }),
            None => self.raw(&format!("{}.{id}", self.def.id)).into(),
        }
    }
    fn holds(&self, w: &When) -> bool {
        match w {
            When::Equals { field, value } => self.get(field) == *value,
            When::AtLeast { field, value } => self.get(field).parse::<f64>().is_ok_and(|n| n >= *value),
            When::And { all } => all.iter().all(|w| self.holds(w)),
            When::Not { it } => !self.holds(it),
        }
    }
    fn shown(&self, w: &Option<When>) -> bool {
        w.as_ref().is_none_or(|w| self.holds(w))
    }
    fn rows(&self, s: &Block) -> Vec<String> {
        if s.repeat.is_some() {
            self.answers.get(&format!("{}.{}", self.def.id, s.id)).cloned().unwrap_or_default()
        } else {
            vec![String::new()]
        }
    }
    pub fn alerts(&self) -> impl Iterator<Item = &Alert> {
        self.def.alerts.iter().filter(|a| self.holds(&a.when))
    }

    /// Takes what was posted for every question that was on the page. A question that was not there keeps its answer.
    pub fn read(&self, posted: &Answers) -> Answers {
        let mut a = self.answers.clone();
        for s in self.def.sections.iter().filter(|s| self.shown(&s.when)) {
            for row in self.rows(s) {
                for f in s.fields.iter().map(|f| self.def.field(f)).filter(|f| f.work.is_none() && self.shown(&f.when)) {
                    let n = name(self.def, s, &row, f);
                    let got: Vec<String> = posted.get(&n).into_iter().flatten().filter(|v| !v.is_empty()).cloned().collect();
                    if got.is_empty() {
                        a.remove(&n);
                    } else {
                        a.insert(n, got);
                    }
                }
            }
        }
        a
    }
    fn fault(&self, f: &Field, v: &str) -> String {
        if v.is_empty() {
            return String::new();
        }
        let print = |n: f64| n.to_string();
        match f.kind {
            Type::Number => match v.parse::<f64>() {
                Err(_) => "Enter a number.".into(),
                Ok(n) if f.min.is_some_and(|m| n < m) => format!("Enter {} or more.", print(f.min.unwrap())),
                Ok(n) if f.max.is_some_and(|m| n > m) => format!("Enter {} or less.", print(f.max.unwrap())),
                _ => String::new(),
            },
            Type::Sign if v.len() > 20_000 || !v.bytes().all(|b| b.is_ascii_digit() || b" -Mlh".contains(&b)) => {
                "This signature could not be read. Clear it and sign again.".into()
            }
            Type::Date if !("1900"..="2100").contains(&v) => "Enter a date.".into(),
            _ => String::new(),
        }
    }
    pub fn view(&self) -> FormView {
        let bound = |n: Option<f64>| n.map(|n| n.to_string()).unwrap_or_default();
        let sections: Vec<Section> = self
            .def
            .sections
            .iter()
            .filter(|s| self.shown(&s.when))
            .map(|s| {
                let keys = self.rows(s);
                let many = s.repeat.as_ref();
                let (mut filled, mut total, mut missing, mut wrong) = (0, 0, 0, 0);
                let rows = keys
                    .iter()
                    .enumerate()
                    .map(|(i, key)| {
                        let questions = s
                            .fields
                            .iter()
                            .map(|f| self.def.field(f))
                            .filter(|f| self.shown(&f.when))
                            .map(|f| {
                                let name = name(self.def, s, key, f);
                                let got = self.answers.get(&name).cloned().unwrap_or_default();
                                let value = if f.work.is_some() { self.get(&f.id) } else { self.raw(&name).to_string() };
                                let error = self.fault(f, &value);
                                if f.work.is_none() {
                                    total += 1;
                                    filled += !value.is_empty() as u32;
                                    missing += (f.required && value.is_empty()) as u32;
                                    wrong += !error.is_empty() as u32
                                }
                                let options = if f.source.is_empty() { f.options.clone() } else { self.world.options(&f.source) };
                                let (kind, input) = match f.kind {
                                    Type::Text => (Kind::Line, Input::Text),
                                    Type::Number => (Kind::Line, Input::Number),
                                    Type::Date => (Kind::Line, Input::Date),
                                    Type::Area => (Kind::Area, Input::Text),
                                    Type::Pick => (Kind::Pick, Input::Text),
                                    Type::One => (Kind::One, Input::Text),
                                    Type::Many => (Kind::Many, Input::Text),
                                    Type::Tick => (Kind::Tick, Input::Text),
                                    Type::Worked => (Kind::Worked, Input::Text),
                                    Type::Sign => (Kind::Sign, Input::Text),
                                };
                                Question {
                                    id: name.replace('.', "-"),
                                    name,
                                    kind,
                                    input,
                                    label: f.label.clone(),
                                    hint: f.hint.clone(),
                                    required: f.required,
                                    value,
                                    error,
                                    min: bound(f.min),
                                    max: bound(f.max),
                                    step: bound(f.step),
                                    choices: options
                                        .into_iter()
                                        .map(|(value, label)| Choice { on: got.contains(&value), value, label })
                                        .collect(),
                                }
                            })
                            .collect();
                        Row {
                            id: format!("{}-{key}", s.id),
                            key: key.clone(),
                            heading: many.map_or(String::new(), |r| format!("{} {}", r.one, i + 1)),
                            spare: many.is_some_and(|r| keys.len() > r.min),
                            questions,
                        }
                    })
                    .collect();
                let state = if wrong > 0 {
                    Standing::Wrong
                } else if missing == 0 && filled > 0 {
                    Standing::Done
                } else if filled > 0 {
                    Standing::Started
                } else {
                    Standing::Empty
                };
                Section {
                    id: format!("{}-{}", self.def.id, s.id),
                    name: format!("{}.{}", self.def.id, s.id),
                    label: s.label.clone(),
                    state,
                    filled,
                    total,
                    missing,
                    many: many.is_some(),
                    room: many.is_some_and(|r| keys.len() < r.max),
                    add: many.map_or(String::new(), |r| r.add.clone()),
                    rows,
                }
            })
            .collect();
        FormView {
            id: self.def.id.clone(),
            title: self.def.title.clone(),
            filled: sections.iter().map(|s| s.filled).sum(),
            total: sections.iter().map(|s| s.total).sum(),
            ready: sections.iter().all(|s| s.missing == 0 && s.state != Standing::Wrong),
            sections,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Here;
    impl World for Here {
        fn options(&self, _: &str) -> Vec<(String, String)> {
            vec![("p1".into(), "Pat".into())]
        }
        fn work(&self, by: &str, from: &str, and: &str) -> String {
            if by == "sum" { (from.parse::<i64>().unwrap_or(0) + and.parse::<i64>().unwrap_or(0)).to_string() } else { from.into() }
        }
        fn works(&self) -> &[&str] {
            &[]
        }
        fn today(&self) -> String {
            "2030-01-02".into()
        }
    }
    fn post(v: &[(&str, &str)]) -> Answers {
        v.iter().fold(Answers::new(), |mut a, (k, v)| {
            a.entry(k.to_string()).or_default().push(v.to_string());
            a
        })
    }

    #[test]
    fn a_definition_is_checked_where_it_is_written() {
        let read = |from: &str, to: &str| {
            let t = include_str!("../forms/treatment.json");
            assert!(t.contains(from));
            Definition::read("m.json", &t.replacen(from, to, 1), &crate::data::Here).map(|_| ()).map_err(|f| f[0].to_string())
        };
        assert_eq!(read("", ""), Ok(()));
        assert!(
            read(r#""fields": ["photographed", "reason"]"#, r#""fields": ["photographed", "raeson"]"#)
                .unwrap_err()
                .contains("no section asks `reason`")
        );
        assert!(
            read(r#""field": "kind", "value": "textile""#, r#""field": "kind", "value": "textiles""#)
                .unwrap_err()
                .contains("which it never is")
        );
        assert!(read(r#""from": "conservator""#, r#""from": "conservater""#).unwrap_err().contains("did you mean `conservator`?"));
        assert!(read(r#""source": "conservators""#, r#""source": "framers""#).unwrap_err().starts_with("m.json:4:"));
        assert!(read(r#""fn": "sum""#, r#""fn": "total""#).unwrap_err().contains("no function called `total`"));
    }
    #[test]
    fn a_release_knows_each_question_and_choice() {
        let names = crate::data::definitions()[1].names();
        for n in ["treatment.kind", "treatment.kind=textile", "treatment.plan", "treatment.plan.*.who=lender"] {
            assert!(names.iter().any(|x| x == n), "{n}")
        }
        assert!(!names.iter().any(|n| n == "treatment.all"));
    }
    #[test]
    fn every_definition_only_names_what_it_has() {
        for d in crate::data::definitions() {
            let mut a = Answers::new();
            d.begin(&mut a, &Here);
            let f = Form { def: d, answers: &a, world: &Here };
            assert!(!f.view().sections.is_empty());
            assert_eq!(f.alerts().count(), 0)
        }
    }
    #[test]
    fn an_answer_shows_and_hides_what_depends_on_it_and_a_hidden_one_is_kept() {
        let d = crate::data::definitions().iter().find(|d| d.id == "treatment").unwrap();
        let mut a = Answers::new();
        d.begin(&mut a, &Here);
        let turn = |a: &Answers, p: &[(&str, &str)]| Form { def: d, answers: a, world: &Here }.read(&post(p));
        let has = |a: &Answers| Form { def: d, answers: a, world: &Here }.view().sections.iter().any(|s| s.id == "treatment-textile");
        assert!(!has(&a));
        a = turn(&a, &[("treatment.kind", "textile")]);
        assert!(has(&a));
        a = turn(&a, &[("treatment.kind", "textile"), ("treatment.tested", "yes")]);
        a = turn(&a, &[("treatment.kind", "object"), ("treatment.tested", "yes")]);
        assert!(!has(&a));
        a = turn(&a, &[("treatment.kind", "textile")]);
        assert!(has(&a));
        assert_eq!(a["treatment.tested"], ["yes"]);
    }
    #[test]
    fn rows_are_added_and_dropped_within_their_limits() {
        let d = crate::data::definitions().iter().find(|d| d.id == "treatment").unwrap();
        let mut a = Answers::new();
        d.begin(&mut a, &Here);
        d.drop("plan", "r1", &mut a);
        assert_eq!(a["treatment.plan"], ["r1"]);
        for _ in 0..20 {
            d.add("plan", &mut a, &Here)
        }
        assert_eq!(a["treatment.plan"].len(), 10);
        d.drop("plan", "r1", &mut a);
        assert_eq!(a["treatment.plan"][0], "r2");
    }
}
