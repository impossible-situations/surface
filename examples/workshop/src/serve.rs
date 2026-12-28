use crate::{
  data::{self, Attached, Here, Job},
  engine::{Answers, Definition},
  models::*,
  tools::{Around, entries},
};
use axum::{
  Router,
  body::Bytes,
  extract::{Path, Query, State},
  http::{StatusCode, header},
  response::{IntoResponse, Redirect, Response},
  routing::{get, post},
};
use std::{
  collections::HashMap,
  sync::{Arc, RwLock},
};
use surface::{
  Ask, Document, Surface, Upload, UploadError,
  upload::detect_mime,
  view::{View, reader::Reader},
};

pub type All = Arc<RwLock<Vec<Job>>>;
pub type S = State<All>;
pub type Asked = Query<HashMap<String, String>>;
pub type Answer = Result<Response, StatusCode>;
pub const LOST: StatusCode = StatusCode::NOT_FOUND;

pub fn at<'a>(all: &'a mut [Job], id: &str) -> Result<&'a mut Job, StatusCode> {
  all.iter_mut().find(|e| e.id == id).ok_or(LOST)
}
fn at_ref<'a>(all: &'a [Job], id: &str) -> Result<&'a Job, StatusCode> {
  all.iter().find(|e| e.id == id).ok_or(LOST)
}
fn posted(b: &Bytes) -> Answers {
  form_urlencoded::parse(b).fold(Answers::new(), |mut a, (k, v)| {
    a.entry(k.into_owned()).or_default().push(v.into_owned());
    a
  })
}
pub fn one(b: &Bytes, n: &str) -> String {
  form_urlencoded::parse(b).find(|p| p.0 == n).map_or(String::new(), |p| p.1.trim().into())
}

fn whole(ask: &Ask, path: &str, title: &str, about: &str, main: View) -> ([(&'static str, View); 1], Document) {
  let url = format!("{}{path}", ask.origin());
  (
    [("main", main)],
    Document { title: title.into(), body: ask.view("outer", &Outer {}).to_string(), ..Default::default() }
      .canonical(url.clone())
      .meta("description", about)
      .meta("color-scheme", "light dark")
      .meta("og:title", title)
      .meta("og:description", about)
      .meta("og:type", "website")
      .meta("og:url", url)
      .meta("twitter:card", "summary"),
  )
}
fn show(ask: &Ask, path: &str, title: &str, about: &str, main: View) -> Response {
  let (r, d) = whole(ask, path, title, about, main);
  ask.page(&r, d)
}
fn about(e: &Job) -> String {
  format!("Conservation record for {}. {}, {}.", e.piece.name, e.piece.made, e.piece.lender)
}

fn job(ask: &Ask, e: &Job, panel: &str) -> View {
  refused(ask, e, panel, "")
}
fn refused(ask: &Ask, e: &Job, panel: &str, refusal: &str) -> View {
  let around = Around { ask, path: format!("/jobs/{}", e.id), job: e, refusal };
  let all = entries(&around);
  let open = all.iter().find(|x| x.id == panel && x.opens == Opens::Panel);
  let forms: Vec<FormView> = e
    .forms()
    .iter()
    .map(|f| FormView {
      submitted: e.sent.is_some(),
      locked: e.locked(&f.def.id),
      at: e.sent.as_ref().map(|s| s.0).unwrap_or_default(),
      ..f.view()
    })
    .collect();
  let faults: Vec<String> = forms
    .iter()
    .flat_map(|f| &f.sections)
    .flat_map(|s| &s.rows)
    .flat_map(|r| &r.questions)
    .filter(|q| !q.error.is_empty())
    .map(|q| q.id.clone())
    .collect();
  let done = e.sent.is_some() && e.open.is_empty();
  ask.view(
    "job",
    &JobPage {
      query: open.map_or(String::new(), |o| format!("?panel={}", o.id)),
      name: e.piece.name.clone(),
      made: e.piece.made.clone(),
      lender: e.piece.lender.clone(),
      dirty: e.draft != e.saved,
      ready: !done && forms.iter().all(|f| f.ready),
      done,
      amending: !e.open.is_empty(),
      wrong: faults.len() as u32,
      first_wrong: faults.first().cloned().unwrap_or_default(),
      forms,
      panel: open.map_or("", |o| o.id).into(),
      panel_title: open.map_or("", |o| o.label).into(),
      panel_body: open.map(|o| (o.draw)(&around)).unwrap_or_default(),
      tools: all
        .iter()
        .map(|x| Tool {
          id: x.id.into(),
          label: x.label.into(),
          icon: x.icon,
          opens: x.opens,
          count: (x.count)(&around),
          on: x.id == panel,
        })
        .collect(),
      path: around.path.clone(),
    },
  )
}
fn keep(e: &mut Job, b: &Bytes) {
  let got = posted(b);
  for d in data::definitions() {
    if !e.locked(&d.id)
      && let Some(f) = e.form(&d.id)
    {
      e.draft = f.read(&got)
    }
  }
}
fn part(name: &str) -> Option<(&'static Definition, &str)> {
  let (form, rest) = name.split_once('.')?;
  Some((data::definitions().iter().find(|d| d.id == form)?, rest))
}

async fn bench(State(all): S, ask: Ask) -> Response {
  let rows = all
    .read()
    .unwrap()
    .iter()
    .map(|e| BenchRow {
      id: e.id.clone(),
      name: e.piece.name.clone(),
      number: e.piece.number.clone(),
      started: e.draft != data::start(),
      done: e.sent.is_some(),
    })
    .collect();
  show(&ask, "/jobs", "On the bench", "Conservation jobs on the bench.", ask.view("bench", &Bench { rows }))
}
fn registered(n: &str) -> bool {
  n.split_once('.')
    .is_some_and(|(year, count)| year.len() == 4 && [year, count].iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
}

async fn open(State(all): S, Path(id): Path<String>, Query(q): Asked, ask: Ask) -> Answer {
  let (path, name, desc, main) = {
    let all = all.read().unwrap();
    let e = at_ref(&all, &id)?;
    (format!("/jobs/{}", e.id), e.piece.name.clone(), about(e), job(&ask, e, q.get("panel").map_or("", |p| p)))
  };
  Ok(show(&ask, &path, &name, &desc, main))
}
async fn draft(State(all): S, Path(id): Path<String>, Query(q): Asked, ask: Ask, b: Bytes) -> Answer {
  let (path, name, desc, main) = {
    let mut all = all.write().unwrap();
    let e = at(&mut all, &id)?;
    keep(e, &b);
    let act = |n| Some(one(&b, n)).filter(|v| !v.is_empty());
    if let Some(n) = act("add")
      && let Some((d, s)) = part(&n)
    {
      d.add(s, &mut e.draft, &Here)
    }
    if let Some(n) = act("drop")
      && let Some((d, rest)) = part(&n)
      && let Some((s, row)) = rest.split_once('.')
    {
      d.drop(s, row, &mut e.draft)
    }
    if let Some(n) = act("ack") {
      e.seen.insert(n);
    }
    if let Some(n) = act("unlock") {
      e.open.insert(n);
    }
    if let Some(n) = act("lock")
      && let Some((_, sent)) = &e.sent
    {
      let own = |k: &String| k.split('.').next() == Some(&n);
      e.draft.retain(|k, _| !own(k));
      e.draft.extend(sent.iter().filter(|x| own(x.0)).map(|(k, v)| (k.clone(), v.clone())));
      e.open.remove(&n);
    }
    let main = job(&ask, e, q.get("panel").map_or("", |p| p));
    if ask.patch {
      return Ok(ask.answer().region("main", &main).send());
    }
    (format!("/jobs/{}", e.id), e.piece.name.clone(), about(e), main)
  };
  Ok(show(&ask, &path, &name, &desc, main))
}
async fn save(State(all): S, Path(id): Path<String>, Query(q): Asked, ask: Ask, b: Bytes) -> Answer {
  let (path, name, desc, main) = {
    let mut all = all.write().unwrap();
    let e = at(&mut all, &id)?;
    keep(e, &b);
    e.saved = e.draft.clone();
    let main = job(&ask, e, q.get("panel").map_or("", |p| p));
    if ask.patch {
      return Ok(ask.answer().region("main", &main).toast("Saved").send());
    }
    (format!("/jobs/{}", e.id), e.piece.name.clone(), about(e), main)
  };
  Ok(show(&ask, &path, &name, &desc, main))
}
async fn complete(State(all): S, Path(id): Path<String>, Query(q): Asked, ask: Ask, b: Bytes) -> Answer {
  let (ready, path, name, desc, main) = {
    let mut all = all.write().unwrap();
    let e = at(&mut all, &id)?;
    keep(e, &b);
    let ready = e.forms().iter().all(|f| f.view().ready);
    if ready {
      e.saved = e.draft.clone();
      e.sent = Some((Reader::now(), e.draft.clone()));
      e.open.clear()
    }
    let main = job(&ask, e, q.get("panel").map_or("", |p| p));
    (ready, format!("/jobs/{}", e.id), e.piece.name.clone(), about(e), main)
  };
  let (r, d) = whole(&ask, &path, &name, &desc, main);
  if !ready {
    return Ok(ask.refuse(&r, d));
  }
  Ok(if ask.patch { ask.answer().region("main", &r[0].1).open("complete").send() } else { ask.page(&r, d) })
}
fn missing(ask: &Ask, e: &Job, field: &str, typed: &str, refusal: &str) -> Result<View, StatusCode> {
  let label = match field {
    "number" => "Register number",
    "kept" => "Where it is kept",
    _ => return Err(LOST),
  };
  Ok(ask.view(
    "missing",
    &Missing {
      path: format!("/jobs/{}", e.id),
      who: e.piece.name.clone(),
      field: field.into(),
      label: label.into(),
      typed: typed.into(),
      refusal: refusal.into(),
    },
  ))
}
async fn tool(State(all): S, Path((id, tool)): Path<(String, String)>, ask: Ask) -> Answer {
  let all = all.read().unwrap();
  let e = at_ref(&all, &id)?;
  if let Some(field) = tool.strip_prefix("missing-") {
    return Ok(ask.answer().region("tool", &missing(&ask, e, field, "", "")?).send());
  }
  let around = Around { ask: &ask, path: format!("/jobs/{id}"), job: e, refusal: "" };
  let entry = entries(&around).into_iter().find(|x| x.id == tool && x.opens != Opens::Panel).ok_or(LOST)?;
  Ok(ask.answer().region(if entry.opens == Opens::Menu { "tool-menu" } else { "tool" }, &(entry.draw)(&around)).send())
}
async fn piece(State(all): S, Path(id): Path<String>, Query(q): Asked, ask: Ask, b: Bytes) -> Answer {
  let mut all = all.write().unwrap();
  let e = at(&mut all, &id)?;
  let (number, kept) = (one(&b, "number"), one(&b, "kept"));
  let field = if form_urlencoded::parse(&b).any(|p| p.0 == "number") { "number" } else { "kept" };
  let refusal = match field {
    "number" if !registered(&number) => "A register number is a year and a count, such as 1931.42.",
    "kept" if kept.is_empty() => "Say where it is kept.",
    _ => "",
  };
  if !refusal.is_empty() {
    return Ok(
      ask.answer().region("tool", &missing(&ask, e, field, if field == "number" { &number } else { &kept }, refusal)?).refused().send(),
    );
  }
  if field == "number" {
    e.piece.number = number
  } else {
    e.piece.kept = kept
  }
  Ok(ask.answer().region("main", &job(&ask, e, q.get("panel").map_or("", |p| p))).toast("Register updated").send())
}
async fn note(State(all): S, Path(id): Path<String>, ask: Ask, b: Bytes) -> Answer {
  let mut all = all.write().unwrap();
  let e = at(&mut all, &id)?;
  let words = one(&b, "words");
  if !words.is_empty() {
    let id = format!("n{}", e.notes.len() + 1);
    e.notes.insert(0, Note { id, words, by: "You".into(), at: Reader::now() })
  }
  let to = format!("/jobs/{id}?panel=notes");
  Ok(if ask.patch { ask.answer().region("main", &job(&ask, e, "notes")).send() } else { Redirect::to(&to).into_response() })
}
const LARGE: usize = 5_000_000;
const MANY: usize = 20_000_000;
async fn attached(mut sent: Upload) -> Result<Vec<Attached>, String> {
  let mut all = vec![];
  let why = loop {
    let part = match sent.next().await {
      Ok(Some(p)) => p,
      Ok(None) => break None,
      Err(e) => break Some(lost(e)),
    };
    let Some(name) = part.file.filter(|n| !n.is_empty()) else { continue };
    let mut bytes = vec![];
    let end = loop {
      match sent.chunk().await {
        Ok(Some(b)) if bytes.len() + b.len() > LARGE => {
          break Some(format!("{name} is too large. The most a file can be is 5 MB."));
        }
        Ok(Some(b)) => bytes.extend_from_slice(&b),
        Ok(None) => break None,
        Err(e) => break Some(lost(e)),
      }
    };
    if end.is_some() {
      break end;
    }
    let Some(kind) = detect_mime(&bytes).filter(|k| ["application/pdf", "image/jpeg", "image/png", "image/heic"].contains(k)) else {
      break Some(format!("{name} is not a PDF or a photo."));
    };
    all.push(Attached { id: String::new(), name, kind, at: Reader::now(), bytes: bytes.into() });
  };
  if let Some(why) = why {
    sent.dismiss().await;
    return Err(why);
  }
  if all.is_empty() { Err("Choose a file first.".into()) } else { Ok(all) }
}
fn lost(e: UploadError) -> String {
  if e == UploadError::TooLarge { "Attach less at once. The most is 20 MB.".into() } else { "The upload did not finish. Try again.".into() }
}
async fn attach(State(all): S, Path(id): Path<String>, ask: Ask, sent: Upload) -> Answer {
  let got = attached(sent.max_bytes(MANY)).await;
  let mut all = all.write().unwrap();
  let e = at(&mut all, &id)?;
  let count = match got {
    Err(why) => {
      let main = refused(&ask, e, "files", &why);
      let (r, d) = whole(&ask, &format!("/jobs/{}", e.id), &e.piece.name, &about(e), main);
      return Ok(ask.refuse(&r, d));
    }
    Ok(files) => {
      let n = files.len();
      for f in files {
        let id = format!("f{}", e.files.len() + 1);
        e.files.insert(0, Attached { id, ..f })
      }
      n
    }
  };
  let main = job(&ask, e, "files");
  Ok(if ask.patch {
    ask.answer().region("main", &main).toast(if count == 1 { "File attached" } else { "Files attached" }).send()
  } else {
    Redirect::to(&format!("/jobs/{id}?panel=files")).into_response()
  })
}
async fn file(State(all): S, Path((id, file)): Path<(String, String)>) -> Answer {
  let all = all.read().unwrap();
  let f = at_ref(&all, &id)?.files.iter().find(|f| f.id == file).ok_or(LOST)?;
  let named = format!("attachment; filename*=UTF-8''{}", surface::view::expr::encoded(&f.name));
  Ok(
    (
      [
        (header::CONTENT_TYPE, f.kind.to_string()),
        (header::CONTENT_DISPOSITION, named),
        (header::CONTENT_SECURITY_POLICY, "sandbox".into()),
        (header::CACHE_CONTROL, "private, no-store".into()),
      ],
      f.bytes.clone(),
    )
      .into_response(),
  )
}
async fn look_again(State(all): S, Path(id): Path<String>, ask: Ask, b: Bytes) -> Answer {
  let mut all = all.write().unwrap();
  let e = at(&mut all, &id)?;
  let on = one(&b, "on");
  let after =
    on.parse::<jiff::civil::Date>().ok().zip(ask.reader.today().parse::<jiff::civil::Date>().ok()).is_some_and(|(d, today)| d > today);
  if !after {
    return Ok(
      ask
        .answer()
        .region(
          "tool",
          &ask.view("look-again", &LookAgain { path: format!("/jobs/{id}"), on, refusal: "Choose a day after today.".into() }),
        )
        .refused()
        .send(),
    );
  }
  e.notes
    .insert(0, Note { id: format!("n{}", e.notes.len() + 1), words: format!("Look again on {on}."), by: "You".into(), at: Reader::now() });
  Ok(ask.answer().toast("Added to the diary").send())
}

pub fn routes(_: Surface) -> Router {
  let all: All = Arc::new(RwLock::new(data::jobs()));
  Router::new()
    .route("/jobs", get(bench))
    .route("/jobs/{id}", get(open))
    .route("/jobs/{id}/draft", post(draft))
    .route("/jobs/{id}/save", post(save))
    .route("/jobs/{id}/complete", post(complete))
    .route("/jobs/{id}/piece", post(piece))
    .route("/jobs/{id}/notes", post(note))
    .route("/jobs/{id}/files", post(attach))
    .route("/jobs/{id}/files/{file}", get(file))
    .route("/jobs/{id}/look-again", post(look_again))
    .route("/jobs/{id}/tools/{tool}", get(tool))
    .route(
      "/jobs/{id}/print/{paper}",
      get(|Path((_, paper)): Path<(String, String)>, ask: Ask| async move {
        ask.document(
          Document {
            title: "Print".into(),
            body: format!("<main><h1>{}</h1></main>", surface::http::escape(&paper)),
            ..Default::default()
          }
          .meta("description", format!("Printable {paper} sheet."))
          .meta("color-scheme", "light dark")
          .meta("robots", "noindex"),
        )
      }),
    )
    .with_state(all)
}
