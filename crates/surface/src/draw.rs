use crate::{Page, Places, release::Compiled};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use surface_view::{Moment, reader::Reader, render};

/// One line of what another program asks for. What it leaves out is as `surface.json` has it.
#[derive(Deserialize)]
struct Wanted {
    view: String,
    data: Value,
    language: Option<String>,
    zone: Option<String>,
    now: Option<i64>,
}

/// Draws views for a program in any language: a line of JSON in, a line of JSON out, in the same order.
pub(crate) fn serve(places: &Places, pages: &[Page]) -> Result<(), String> {
    let b = Compiled::read(&places.build)?;
    b.fits(pages)?;
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let said = one(&b, pages, &line).map_or_else(|e| json!({"error": e}), |html| json!({"html": html}));
        writeln!(out, "{said}").and_then(|()| out.flush()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn one(b: &Compiled, pages: &[Page], line: &str) -> Result<String, String> {
    let w: Wanted = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let (plan, page) = b
        .plans
        .iter()
        .find(|p| p.name == w.view)
        .zip(pages.iter().find(|p| p.name == w.view))
        .ok_or_else(|| format!("there is no view `{}`", w.view))?;
    if let Some(field) = page.ty.missing(&w.data) {
        return Err(format!("{}: `{field}` is missing or has another type", w.view));
    }
    let r = &b.config.reader;
    let reader = Reader::new(
        w.language.as_deref().unwrap_or(&r.language),
        w.zone.as_deref().unwrap_or(&r.zone),
        None,
        w.now.map_or_else(Reader::now, Moment),
    );
    Ok(render::render(plan, &w.data, &reader))
}
