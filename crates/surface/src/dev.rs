use crate::{
  Page, Places, ReadForms, Settings,
  build::build,
  check::{self, list},
  http::{News, Now, Surface},
  places::FRAMEWORK,
  reads::clock,
  serve::Window,
};
use std::{
  collections::BTreeMap,
  path::{Path, PathBuf},
  thread::sleep,
  time::{Duration, Instant, SystemTime},
};
use tokio::sync::watch;

type Times = BTreeMap<PathBuf, SystemTime>;
fn times(dirs: &[PathBuf], ends: &[&str]) -> Times {
  fn walk(at: &Path, ends: &[&str], out: &mut Times) {
    if at.is_dir() {
      for f in std::fs::read_dir(at).into_iter().flatten().flatten() {
        let name = f.file_name();
        let p = f.path();
        if p.is_dir() && (name == "target" || name == "build" || name == "node_modules" || name.to_string_lossy().starts_with('.')) {
          continue;
        }
        walk(&p, ends, out)
      }
      return;
    }
    let n = at.to_string_lossy();
    if ends.iter().any(|e| n.ends_with(e))
      && !n.ends_with(".types.ts")
      && let Ok(t) = at.metadata().and_then(|m| m.modified())
    {
      out.insert(at.into(), t);
    }
  }
  let mut out = Times::new();
  for d in dirs {
    walk(d, ends, &mut out)
  }
  out
}
struct Deps {
  file: Option<PathBuf>,
  at: Option<SystemTime>,
  paths: Vec<PathBuf>,
}
impl Deps {
  fn new() -> Deps {
    Self::from(std::env::current_exe().ok().map(|p| p.with_added_extension("d")))
  }
  fn from(file: Option<PathBuf>) -> Deps {
    Deps { file, at: None, paths: vec![] }
  }
  fn times(&mut self) -> Times {
    let mtime = self.file.as_ref().and_then(|p| p.metadata().and_then(|m| m.modified()).ok());
    if mtime != self.at {
      self.at = mtime;
      let mut paths: Vec<PathBuf> = self
        .file
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|made| {
          made
            .replace("\\ ", "\0")
            .split_whitespace()
            .skip(1)
            .filter(|f| !f.ends_with(':'))
            .map(|f| PathBuf::from(f.replace('\0', " ")))
            .collect()
        })
        .unwrap_or_default();
      paths.sort();
      paths.dedup();
      self.paths = paths;
    }
    let mut out = Times::new();
    for f in &self.paths {
      if let Ok(t) = f.metadata().and_then(|m| m.modified()) {
        out.insert(f.clone(), t);
      }
    }
    out
  }
}

fn attempt(name: &str, among: bool, pages: &[Page], p: &Places, forms: Option<ReadForms>) -> Result<Now, String> {
  let (t, c) = (Instant::now(), p.config()?);
  let b = check::whole(&c, p, pages, forms).map_err(|f| list(&f))?;
  let (r, _) = build(&c, p, &b, true)?;
  if !b.notes.is_empty() && !among {
    println!("{}", list(&b.notes))
  }
  println!("{name}ready in {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
  Ok(Now::new(r, b.plans, b.texts, b.letters))
}

fn watched_dirs(p: &Places) -> Result<Vec<PathBuf>, String> {
  let c = p.config()?;
  Ok(
    c.sources
      .iter()
      .chain(&c.themes)
      .chain(&c.behaviours)
      .map(|s| p.at(s))
      .chain([p.source.join("surface.json"), format!("{FRAMEWORK}/runtime").into()])
      .collect(),
  )
}

pub(crate) fn run(settings: Settings, pages: Vec<Page>, mut p: Places) -> Result<Surface, String> {
  p.build.push("dev");
  let watched = watched_dirs(&p)?;
  let views = move || times(&watched, &[".html", ".md", ".css", ".ts", ".svg", ".woff2", ".json"]);
  let mut deps = Deps::new();
  let (code, mut seen, name, among) = (deps.times(), views(), settings.named(), settings.among);
  let first = loop {
    match attempt(&name, among, &pages, &p, settings.forms) {
      Ok(b) => break b,
      Err(e) => eprintln!("{e}\nwaiting for a change"),
    }
    while views() == seen {
      restart(&mut deps, &code);
      sleep(Duration::from_millis(150))
    }
    seen = views();
  };
  let start = clock();
  let (tell, news) = watch::channel(News { at: start, full: start, css: first.release.files["app.css"].clone(), faults: String::new() });
  let forms = settings.forms;
  let s = Surface::new(p.config()?, &p, settings, first, Some(news), Window::DEV);
  let live = s.clone();
  std::thread::spawn(move || {
    loop {
      sleep(Duration::from_millis(150));
      if live.is_stopped() {
        return;
      }
      restart(&mut deps, &code);
      let next = views();
      if next == seen {
        continue;
      }
      let style = next.len() == seen.len()
        && next.iter().all(|(n, t)| {
          (n.extension().is_some_and(|e| e == "css") && n.file_name().is_none_or(|f| f != surface_view::FACES)) || seen.get(n) == Some(t)
        });
      let broken = !tell.borrow().faults.is_empty();
      seen = next;
      match attempt(&name, among, &pages, &p, forms) {
        Ok(next) => {
          let css = next.release.files["app.css"].clone();
          live.swap(next);
          tell.send_modify(|n| {
            let at = clock().max(n.at + 1);
            *n = News { at, full: n.full, css, faults: String::new() };
            if !style || broken {
              n.full = at
            }
          });
        }
        Err(e) => {
          eprintln!("{e}");
          tell.send_modify(|n| {
            n.at = clock().max(n.at + 1);
            n.faults = e
          })
        }
      }
    }
  });
  Ok(s)
}

fn restart(deps: &mut Deps, code: &Times) {
  if deps.times() != *code {
    println!("Rust changed, compiling");
    std::process::exit(75)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn deps_caches_parsed_paths_and_reloads_when_depfile_changes() {
    let dir = std::env::temp_dir().join(format!("surface-dev-deps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a.rs");
    let b = dir.join("b.rs");
    let dep = dir.join("app.d");
    std::fs::write(&a, "fn a() {}").unwrap();
    std::fs::write(&b, "fn b() {}").unwrap();
    std::fs::write(&dep, format!("app: {} {}\n", a.display(), a.display())).unwrap();

    let mut deps = Deps::from(Some(dep.clone()));
    let first = deps.times();
    assert_eq!(deps.paths, vec![a.clone()]);
    assert_eq!(first.len(), 1);
    assert!(first.contains_key(&a));

    let cached_at = deps.at;
    let second = deps.times();
    assert_eq!(second, first);
    assert_eq!(deps.at, cached_at);

    std::fs::File::options().write(true).open(&dep).unwrap().set_modified(SystemTime::now() + Duration::from_secs(2)).unwrap();
    std::fs::write(&dep, format!("app: {} {}\n", a.display(), b.display())).unwrap();
    std::fs::File::options().write(true).open(&dep).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();
    let third = deps.times();
    assert_eq!(deps.paths, vec![a.clone(), b.clone()]);
    assert_eq!(third.len(), 2);
    assert!(third.contains_key(&b));

    let _ = std::fs::remove_dir_all(&dir);
  }
}
