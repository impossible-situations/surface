use crate::{
  Config, Places,
  check::{self, Checked},
  release::{Compiled, Release},
  scripts::{self, Wanted, module},
};
use std::{
  collections::{BTreeMap, HashSet},
  path::{Path, PathBuf},
  sync::atomic::{AtomicUsize, Ordering},
};
use surface_view::{FACES, File, digest, hashed, script};

struct Entries {
  taken: BTreeMap<String, PathBuf>,
  want: Wanted,
}
impl Entries {
  fn claim(&mut self, name: &str, at: PathBuf) -> Result<(), String> {
    match self.taken.insert(name.into(), at.clone()) {
      Some(was) if was != at => {
        Err(format!("two browser modules are called `{name}`: {} and {}. Rename one of them", was.display(), at.display()))
      }
      _ => Ok(()),
    }
  }
  fn framework(&mut self, name: &str, at: PathBuf) -> Result<(), String> {
    self.want.framework.insert(name.into(), at.clone());
    self.claim(name, at)
  }
  fn app(&mut self, name: &str, at: PathBuf) -> Result<(), String> {
    self.want.app.insert(name.into(), at.clone());
    self.claim(name, at)
  }
}
pub(crate) fn brotli(bytes: &[u8]) -> Vec<u8> {
  let mut out = vec![];
  brotli::BrotliCompress(
    &mut &*bytes,
    &mut out,
    &brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 22, size_hint: bytes.len(), ..Default::default() },
  )
  .expect("memory takes what is written to it");
  out
}
fn each<T: Sync, R: Send>(all: &[T], make: impl Fn(&T) -> R + Sync) -> Vec<R> {
  if all.is_empty() {
    return vec![];
  }
  let workers = all.len().min(std::thread::available_parallelism().map_or(4, |n| n.get()));
  if workers == 1 {
    return all.iter().map(make).collect();
  }
  let next = AtomicUsize::new(0);
  let work = || {
    std::iter::from_fn(|| {
      let i = next.fetch_add(1, Ordering::Relaxed);
      all.get(i).map(|x| (i, make(x)))
    })
    .collect::<Vec<_>>()
  };
  let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
    (0..workers)
      .map(|_| s.spawn(work))
      .collect::<Vec<_>>()
      .into_iter()
      .flat_map(|t| t.join().expect("compressing does not panic"))
      .collect()
  });
  out.sort_by_key(|x| x.0);
  out.into_iter().map(|x| x.1).collect()
}

pub(crate) struct Sizes {
  files: BTreeMap<String, (usize, usize)>,
  own: BTreeMap<String, usize>,
}

fn valid_module(n: &str) -> bool {
  !n.is_empty()
    && !matches!(n, "core" | "island")
    && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    && module(n).is_file()
}

pub(crate) fn build(c: &Config, p: &Places, b: &Checked, dev: bool) -> Result<(Release, Sizes), String> {
  let io = |e: std::io::Error| e.to_string();
  let (work, out) = (p.build.join("modules"), p.build.join("assets"));
  let _ = std::fs::remove_dir_all(&work);
  for d in [&work, &out] {
    std::fs::create_dir_all(d).map_err(io)?
  }
  let work = std::fs::canonicalize(&work).map_err(io)?;
  let put = |n: String, t: &str| std::fs::write(work.join(n), t).map_err(io);

  if let Some(n) = c.modules.wanted.iter().chain(&c.modules.always).chain(c.modules.kinds.values().flatten()).find(|n| !valid_module(n)) {
    return Err(format!("surface.json: there is no module `{n}`"));
  }
  let mut entries = Entries { taken: BTreeMap::new(), want: Wanted::default() };
  for (kind, always) in
    std::iter::once(("core".to_string(), &c.modules.always)).chain(c.modules.kinds.iter().map(|(k, a)| (format!("core.{k}"), a)))
  {
    entries.claim(&kind, module("core").with_extension(&kind))?;
    let links = |names: &[String]| names.iter().any(|n| n == "links");
    let back = (links(&c.modules.always) && !links(always)).then(|| "back".to_string());
    entries.want.cores.insert(kind, always.iter().cloned().chain(back).collect());
  }
  for n in &c.modules.wanted {
    entries.framework(n, module(n))?;
  }
  let offered: Vec<_> = c.themes.iter().map(|t| p.at(t)).collect();
  let wanted = |k: &str, f: &File| b.plans.iter().any(|p| p.islands.contains(k)) || offered.iter().any(|t| f.path.starts_with(t));
  for (n, f) in &b.files.0 {
    let Some(k) = n.strip_suffix(".ts") else { continue };
    if b.files.island(n) && wanted(k, f) {
      entries.app(k, std::fs::canonicalize(&f.path).map_err(io)?)?;
    }
  }
  for q in b.plans.iter().filter(|q| !q.live.is_empty()) {
    let types = script::types(q);
    put(format!("{}.js", q.name), &script::module(q))?;
    put(format!("{}.types.ts", q.name), &types)?;
    let kept = b.files.0[&q.file].path.with_file_name(format!("{}.types.ts", q.name));
    if std::fs::read_to_string(&kept).ok().as_ref() != Some(&types) {
      std::fs::write(kept, &types).map_err(io)?
    }
    let own = format!("{}.ts", q.name);
    if b.files.0.contains_key(&own) {
      put(own.clone(), &b.files.text(&own))?;
    }
    entries.app(&q.name, work.join(format!("{}.js", q.name)))?;
  }
  if dev {
    for (n, at) in scripts::dev() {
      entries.framework(&n, at)?
    }
  }

  let (scripts, needed) = scripts::make(c, p, &entries.want, &work)?;
  let made: BTreeMap<String, String> =
    scripts.into_iter().map(|(n, t)| (format!("{n}.js"), t)).chain([("app.css".to_string(), b.css.clone())]).collect();
  let small: BTreeMap<String, Vec<u8>> = if dev {
    BTreeMap::new()
  } else {
    let all: Vec<(&str, &[u8])> = made
      .iter()
      .map(|(n, t)| (n.as_str(), t.as_bytes()))
      .chain(b.assets.keys().filter(|n| !n.ends_with(".woff2")).map(|n| (n.as_str(), b.files.0[n].bytes.as_slice())))
      .collect();
    all.iter().map(|x| x.0.to_string()).zip(each(&all, |x| brotli(x.1))).collect()
  };
  let own: BTreeMap<String, usize> = if dev || c.budgets.view_css.is_none() {
    BTreeMap::new()
  } else {
    let all: Vec<_> = check::without_each(b).into_iter().collect();
    let sizes = each(&all, |x| small["app.css"].len().saturating_sub(brotli(x.1.as_bytes()).len()));
    all.into_iter().map(|x| x.0).zip(sizes).collect()
  };
  scripts::types(c, p, dev)?;

  let mut sizes = BTreeMap::new();
  for (n, t) in &made {
    sizes.insert(n.clone(), (t.len(), small.get(n).map_or(0, Vec::len)));
  }
  for n in b.assets.keys() {
    let f = &b.files.0[n].bytes;
    sizes.insert(n.clone(), (f.len(), small.get(n).map_or(0, Vec::len)));
  }
  let sizes = Sizes { files: sizes, own };
  if !dev {
    let over = sizes.over(c);
    if !over.is_empty() {
      return Err(over.join("\n"));
    }
  }

  let mut files = BTreeMap::new();
  let mut keep = |n: &str, bytes: &[u8]| -> Result<(), String> {
    let real = hashed(n, bytes);
    let to = out.join(&real);
    if !to.exists() {
      std::fs::write(&to, bytes).map_err(io)?
    }
    if !dev
      && let Some(br) = small.get(n)
      && !beside(&to).exists()
    {
      std::fs::write(beside(&to), br).map_err(io)?
    }
    files.insert(n.to_string(), real);
    Ok(())
  };
  for (n, t) in &made {
    keep(n, t.as_bytes())?;
  }
  for n in b.assets.keys() {
    keep(n, &b.files.0[n].bytes)?;
  }

  let mut views: String = b.files.0.iter().filter(|(n, _)| n.contains(".view.")).map(|(_, f)| digest(&f.bytes)).collect();
  views.push_str(&digest(&serde_json::to_vec(c).unwrap()));
  let mut imports = BTreeMap::from([("@surface/core".to_string(), format!("/assets/{}", files["core.js"]))]);
  for n in &c.modules.wanted {
    if n == "follow" || needed.contains(n) {
      imports.insert(format!("@surface/{n}"), format!("/assets/{}", files[&format!("{n}.js")]));
    }
  }
  let face = b.files.text(FACES).split("url(\"/assets/").nth(1).and_then(|f| f.split('"').next()).map(String::from);
  let r = Release::new(files, imports, b.plans.iter().flat_map(|p| p.sends.clone()).collect(), face, &views);
  if !dev {
    let kept: HashSet<String> = r.files.values().flat_map(|f| [f.clone(), format!("{f}.br")]).collect();
    for f in std::fs::read_dir(&out).map_err(io)?.flatten() {
      if !kept.contains(f.file_name().to_string_lossy().as_ref()) {
        let _ = std::fs::remove_file(f.path());
      }
    }
    Compiled::write(c, b, &p.build)?
  }
  let tmp = p.build.join(format!(".release.{}.json", std::process::id()));
  std::fs::write(&tmp, serde_json::to_vec_pretty(&r).unwrap()).map_err(io)?;
  std::fs::rename(&tmp, p.build.join("release.json")).map_err(io)?;
  Ok((r, sizes))
}

fn beside(f: &Path) -> PathBuf {
  f.with_added_extension("br")
}

type Group<'a> = (&'a str, &'a dyn Fn(&str) -> bool);

impl Sizes {
  fn over(&self, c: &Config) -> Vec<String> {
    let mut out = vec![];
    for (n, most) in &c.budgets.files {
      let Some((raw, br)) = self.files.get(n) else {
        out.push(format!("surface.json: budget `{n}` matches no built file"));
        continue;
      };
      let size = if *br > 0 { *br } else { *raw };
      if size > *most {
        let kind = if *br > 0 { "compressed" } else { "raw" };
        out.push(format!("{n} is {size} bytes {kind}, over its budget of {most}"));
      }
    }
    if let Some(most) = c.budgets.view_css {
      for (v, n) in &self.own {
        if *n > most {
          out.push(format!("{v} adds {n} bytes to the stylesheet that no other view uses, over the budget of {most} for view_css"));
        }
      }
    }
    out
  }
  pub(crate) fn print(&self, c: &Config) {
    println!("{:>31}{:>8}", "bytes", "brotli");
    let is = |n: &str, l: &[String]| l.iter().any(|m| n == format!("{m}.js"));
    let groups: [Group<'_>; 4] = [
      ("on every page", &|n| n.starts_with("core.") || n == "app.css"),
      ("modules, when wanted", &|n| is(n, &c.modules.wanted)),
      ("views and islands", &|n| n.ends_with(".js") && !n.starts_with("core.") && !n.starts_with("surface.") && !is(n, &c.modules.wanted)),
      ("other files", &|n| !n.ends_with(".js") && n != "app.css"),
    ];
    for (g, f) in groups {
      println!("{g}");
      for (n, (raw, br)) in self.files.iter().filter(|x| f(x.0)) {
        println!(
          "  {n:<22}{raw:>7}{:>8}{}",
          if *br == 0 { "-".into() } else { br.to_string() },
          c.budgets.files.get(n).map(|b| format!("  of {b}")).unwrap_or_default()
        )
      }
    }
    let mut own: Vec<_> = self.own.iter().filter(|x| *x.1 > 0).collect();
    own.sort_by(|a, b| b.1.cmp(a.1));
    println!("in app.css for one view alone");
    for (n, br) in own {
      println!("  {n:<22}{:>7}{br:>8}{}", "-", c.budgets.view_css.map(|b| format!("  of {b}")).unwrap_or_default())
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;
  use surface_view::{Model, Shape, Ty};

  struct Blank;
  impl Model for Blank {
    fn ty() -> Ty {
      Ty::Struct(Shape { name: "Blank".into(), fields: vec![], blank: json!({}) })
    }
  }

  #[test]
  fn importmap_prunes_island_only_modules_while_keeping_their_files() {
    let dir = std::env::temp_dir().join(format!("surface-build-imports-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let app_dir = dir.join("app");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(app_dir.join("home.view.html"), "<main><x-probe></x-probe></main>").unwrap();
    std::fs::write(
      app_dir.join("x-probe.ts"),
      "import { island } from \"@surface/island\";\nimport { mount } from \"@surface/filter\";\nisland(\"x-probe\", mount);\n",
    )
    .unwrap();
    let cfg: Config = serde_json::from_value(json!({
      "sources": ["app"],
      "modules": {
        "always": ["links", "forms"],
        "wanted": ["patch", "keep", "overlay", "fill", "later", "stream", "follow", "filter"]
      },
      "reader": {"language": "en-AU", "zone": "UTC", "follow": false}
    }))
    .unwrap();
    let places = Places { source: dir.clone(), build: dir.join("build"), store: dir.join("store"), libraries: vec![] };
    let checked = check::check(&cfg, &places, &[crate::page::<Blank>("home")]).unwrap();
    let (release, _) = build(&cfg, &places, &checked, true).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    for n in ["fill", "later", "stream"] {
      assert!(release.files.contains_key(&format!("{n}.js")), "{n}.js missing from release.files");
      assert!(!release.imports.contains_key(&format!("@surface/{n}")), "@surface/{n} should be pruned");
    }
    for n in ["core", "patch", "keep", "overlay", "follow", "filter"] {
      assert!(release.imports.contains_key(&format!("@surface/{n}")), "@surface/{n} missing from release.imports");
    }
  }
}
