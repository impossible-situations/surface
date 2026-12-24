use crate::{
    App, Page, Places, Settings,
    http::Surface,
    release::{self, Compiled, Release},
    serve::serve,
    store::Folder,
};
#[cfg(feature = "tools")]
use crate::{
    add,
    build::build,
    check::{self, list},
    dev, guide,
    theme::{Offer, Theme},
};
use std::{fmt::Display, io, time::Instant};
#[cfg(feature = "tools")]
use surface_view::{parts, plan::Set};
use tokio::net::TcpListener;

pub(crate) fn or_stop<T>(done: Result<T, impl Display>) -> T {
    done.unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    })
}

pub async fn start(settings: Settings, pages: Vec<Page>) -> Option<Surface> {
    let act = std::env::args().nth(1).unwrap_or("check".into());
    or_stop(go(settings, pages, &act).await)
}

pub async fn listen(port: u16) -> io::Result<TcpListener> {
    let get = |n: &str, d: String| std::env::var(n).ok().filter(|v| !v.is_empty()).unwrap_or(d);
    let host = get("HOST", "127.0.0.1".into());
    let port = get("PORT", port.to_string());
    let at = if host.contains(':') && !host.starts_with('[') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
    let on =
        TcpListener::bind(&at).await.map_err(|e| io::Error::new(e.kind(), format!("{at} is not free ({e}). Set PORT to use another")))?;
    let at = on.local_addr()?;
    println!("http://{at}");
    if std::env::var("OPEN").is_ok_and(|open| open == "1") {
        let opener = if cfg!(target_os = "macos") {
            Some("open")
        } else if cfg!(target_os = "linux") {
            Some("xdg-open")
        } else {
            None
        };
        if let Some(cmd) = opener {
            let _ = std::process::Command::new(cmd).arg(format!("http://{at}")).spawn();
        }
    }
    Ok(on)
}

#[tokio::main]
pub async fn run(app: App) {
    run_async(app).await
}

pub async fn run_async(app: App) {
    let Some(s) = start(app.settings, app.pages).await else { return };
    let on = or_stop(listen(app.port).await);
    let pages = (app.routes)(s.clone()).merge(s.health()).merge(app.alone.unwrap_or_default());
    let all = s.around(pages).merge(app.outside.unwrap_or_default());
    or_stop(serve(&s, on, all).await)
}

pub(crate) async fn go(settings: Settings, pages: Vec<Page>, act: &str) -> Result<Option<Surface>, String> {
    within(Places::new(settings.home).with(settings.libraries.clone()), settings, pages, act).await
}
pub(crate) async fn within(places: Places, settings: Settings, pages: Vec<Page>, act: &str) -> Result<Option<Surface>, String> {
    let t = Instant::now();
    if act == "serve" {
        return Surface::open(settings, &places, pages).map(Some);
    }
    if act == "draw" {
        return crate::draw::serve(&places, &pages).map(|()| None);
    }
    if act == "publish" {
        let c = Compiled::read(&places.build)?.config;
        let own = Folder(places.store.clone());
        println!(
            "{}",
            release::publish(&Release::read(&places.build)?, &places.build, settings.store.as_deref().unwrap_or(&own), &c.accepts).await?
        );
        return Ok(None);
    }
    tools(settings, pages, act, places, t)
}

#[cfg(not(feature = "tools"))]
fn tools(_: Settings, _: Vec<Page>, act: &str, _: Places, _: Instant) -> Result<Option<Surface>, String> {
    Err(format!("this program was built without its tools, so it cannot `{act}`. It has serve, publish and draw"))
}
#[cfg(feature = "tools")]
fn offer(c: &crate::Config, p: &Places) -> Offer {
    Offer { parts: c.themes.iter().map(|t| p.at(t)).collect(), modules: check::modules(c), ..Offer::default() }
}
#[cfg(feature = "tools")]
fn tools(settings: Settings, pages: Vec<Page>, act: &str, places: Places, t: Instant) -> Result<Option<Surface>, String> {
    let c = places.config()?;
    let ms = || t.elapsed().as_secs_f64() * 1e3;
    if act == "dev" {
        return dev::run(settings, pages, places).map(Some);
    }
    let word = |n: usize| std::env::args().nth(n);
    let page = || word(3).ok_or("name the page the theme draws, after the folder");
    if act == "theme" {
        let theme = Theme::at(&offer(&c, &places), &word(2).ok_or("name the theme's folder")?, &page()?).map_err(|f| list(&f))?;
        println!("theme {} holds, {:.1} ms", theme.id, ms());
        return Ok(None);
    }
    if act == "themes" {
        let dir = word(2).ok_or("name the folder that holds the themes")?;
        let (held, bad) = Theme::all(&offer(&c, &places), &dir, &page()?)?;
        for f in &bad {
            eprintln!("{}", list(f))
        }
        let said = format!("{held} themes hold and {} do not, {:.1} ms", bad.len(), ms());
        if !bad.is_empty() {
            return Err(said);
        }
        println!("{said}");
        return Ok(None);
    }
    let names: Vec<String> = std::env::args().skip(2).collect();
    if act == "add" {
        print!("{}", add::add(&c, &places, &names)?);
        return Ok(None);
    }
    if act == "styles" || act == "parts" {
        let files = check::files(&c, &places).map_err(|f| list(&f))?;
        let set = Set::read(&files, &check::modules(&c)).map_err(|f| list(&files.locate(f)))?;
        if act == "parts" && !names.is_empty() {
            let all = guide::all(&files, &set);
            for n in &names {
                let g = all.iter().find(|g| g.is(n)).ok_or_else(|| format!("there is no `{n}`. `parts` alone lists what there is"))?;
                println!("{}", g.markdown())
            }
            return Ok(None);
        }
        print!("{}", if act == "parts" { parts::list(&set.defs, &files) } else { set.css.list() });
        return Ok(None);
    }
    if !matches!(act, "check" | "build") {
        return Err(format!("there is no `{act}`: use dev, check, build, publish, serve, draw, styles, parts, add, theme or themes"));
    }
    let b = check::whole(&c, &places, &pages, settings.forms)
        .map_err(|f| format!("{}\n{} {}, {:.1} ms", list(&f), f.len(), if f.len() == 1 { "fault" } else { "faults" }, ms()))?;
    match act {
        "check" => {
            if !b.notes.is_empty() && !settings.among {
                println!("{}", list(&b.notes))
            }
            println!("{}{} views hold, {:.1} ms", settings.named(), b.plans.len(), ms());
            Ok(None)
        }
        "build" => {
            let b = check::lean(&c, &pages, b).map_err(|f| list(&f))?;
            let (r, sizes) = build(&c, &places, &b, false)?;
            if !settings.among {
                sizes.print(&c)
            }
            let lost = check::unnamed(&b);
            if !lost.is_empty() {
                println!(
                    "a release cannot check these forms, because a field's name comes from data `forms` does not list: {}",
                    lost.join(", ")
                )
            }
            println!("{}release {}, {:.0} ms", settings.named(), r.id, ms());
            Ok(None)
        }
        _ => unreachable!(),
    }
}
