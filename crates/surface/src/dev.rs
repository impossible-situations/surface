use crate::{
    Page, Places, ReadForms, Settings,
    build::build,
    check::{self, list},
    http::{News, Now, Surface},
    places::FRAMEWORK,
    serve::Window,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant, SystemTime},
};
use tokio::sync::watch;

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

type Times = BTreeMap<PathBuf, SystemTime>;
fn times(dirs: &[PathBuf], ends: &[&str]) -> Times {
    fn walk(at: &Path, ends: &[&str], out: &mut Times) {
        if at.is_dir() {
            for f in std::fs::read_dir(at).into_iter().flatten().flatten() {
                let name = f.file_name();
                let p = f.path();
                if p.is_dir() && (name == "target" || name == "build" || name == "node_modules" || name.to_string_lossy().starts_with('.'))
                {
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
fn rust() -> Times {
    let mut out = Times::new();
    let made = std::env::current_exe().ok().and_then(|p| std::fs::read_to_string(p.with_added_extension("d")).ok()).unwrap_or_default();
    for f in made.replace("\\ ", "\0").split_whitespace().skip(1).filter(|f| !f.ends_with(':')).map(|f| PathBuf::from(f.replace('\0', " ")))
    {
        if let Ok(t) = f.metadata().and_then(|m| m.modified()) {
            out.insert(f, t);
        }
    }
    out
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
    Ok(c.sources
        .iter()
        .chain(&c.themes)
        .chain(&c.behaviours)
        .map(|s| p.at(s))
        .chain([p.source.join("surface.json"), format!("{FRAMEWORK}/runtime").into()])
        .collect())
}

pub(crate) fn run(settings: Settings, pages: Vec<Page>, mut p: Places) -> Result<Surface, String> {
    p.build.push("dev");
    let watched = watched_dirs(&p)?;
    let views = move || times(&watched, &[".html", ".md", ".css", ".ts", ".svg", ".woff2", ".json"]);
    let (code, mut seen, name, among) = (rust(), views(), settings.named(), settings.among);
    let first = loop {
        match attempt(&name, among, &pages, &p, settings.forms) {
            Ok(b) => break b,
            Err(e) => eprintln!("{e}\nwaiting for a change"),
        }
        while views() == seen {
            restart(&code);
            sleep(Duration::from_millis(150))
        }
        seen = views();
    };
    let start = now();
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
            restart(&code);
            let next = views();
            if next == seen {
                continue;
            }
            let style = next.len() == seen.len()
                && next.iter().all(|(n, t)| {
                    (n.extension().is_some_and(|e| e == "css") && n.file_name().is_none_or(|f| f != surface_view::FACES))
                        || seen.get(n) == Some(t)
                });
            let broken = !tell.borrow().faults.is_empty();
            seen = next;
            match attempt(&name, among, &pages, &p, forms) {
                Ok(next) => {
                    let css = next.release.files["app.css"].clone();
                    live.swap(next);
                    tell.send_modify(|n| {
                        let at = now().max(n.at + 1);
                        *n = News { at, full: n.full, css, faults: String::new() };
                        if !style || broken {
                            n.full = at
                        }
                    });
                }
                Err(e) => {
                    eprintln!("{e}");
                    tell.send_modify(|n| {
                        n.at = now().max(n.at + 1);
                        n.faults = e
                    })
                }
            }
        }
    });
    Ok(s)
}

fn restart(code: &Times) {
    if rust() != *code {
        println!("Rust changed, compiling");
        std::process::exit(75)
    }
}
