use crate::{
  Config, Library, Places,
  build::brotli,
  config::{ALWAYS, WANTED},
  places::FRAMEWORK,
};
use futures_util::future::try_join_all;
use rolldown::{
  Bundler, BundlerOptions, BundlerTransformOptions, CodeSplittingMode, Either, InputItem, IsExternal, LogLevel, ModuleType, OutputFormat,
  Platform, RawMinifyOptions, ResolveOptions, TsConfig,
};
use rolldown_common::Output;
use rolldown_error::{BuildDiagnostic, EventKind};
use serde::{Deserialize, Serialize};
use std::{
  collections::{BTreeMap, BTreeSet, HashMap},
  future::Future,
  path::{Path, PathBuf},
  sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
  },
};
use surface_view::digest;

const TARGETS: [&str; 3] = ["chrome123", "firefox128", "safari17.5"];
const COPIED: &str = "island";
const BUILT: &str = "built.json";

pub type Code = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
struct Ready {
  from: BTreeMap<String, String>,
  needs: BTreeSet<String>,
  code: String,
}
type Built = BTreeMap<String, Ready>;

#[derive(Default)]
pub struct Wanted {
  pub cores: BTreeMap<String, Vec<String>>,
  pub framework: BTreeMap<String, PathBuf>,
  pub app: BTreeMap<String, PathBuf>,
}

struct ChunkMeta {
  inputs: Vec<PathBuf>,
  imports: Vec<String>,
}

type Bundle = (Code, BTreeMap<String, ChunkMeta>);
type Alias = Vec<(String, Vec<Option<String>>)>;
type External = Arc<dyn Fn(&str) -> bool + Send + Sync>;

fn core() -> PathBuf {
  Path::new(FRAMEWORK).join("runtime/core")
}
pub fn module(name: &str) -> PathBuf {
  core().join(format!("{name}.ts"))
}
pub(crate) fn dev() -> [(String, PathBuf); 2] {
  ["dev", "sheet"].map(|n| (format!("surface.{n}"), Path::new(FRAMEWORK).join(format!("runtime/dev/{n}.ts"))))
}
fn of(from: &Path) -> Option<String> {
  std::fs::read(from).ok().map(|b| digest(&b))
}

#[derive(Default)]
struct Digests(HashMap<PathBuf, Option<String>>);
impl Digests {
  fn of(&mut self, from: &Path) -> Option<&str> {
    if !self.0.contains_key(from) {
      self.0.insert(from.to_path_buf(), of(from));
    }
    self.0.get(from).and_then(Option::as_deref)
  }
}

fn named(always: &[String]) -> String {
  let unique: BTreeSet<&str> = always.iter().map(String::as_str).collect();
  if unique.is_empty() { "core".into() } else { format!("core {}", unique.into_iter().collect::<Vec<_>>().join(" ")) }
}
fn read(root: &Path) -> Built {
  let at = root.join(BUILT);
  match std::fs::read(&at) {
    Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
      eprintln!("{}: {e}", at.display());
      Built::default()
    }),
    Err(_) => Built::default(),
  }
}

struct Sources<'a> {
  libraries: &'a [Library],
  own: Option<PathBuf>,
  shared: BTreeSet<&'a str>,
  digests: Digests,
}
impl Sources<'_> {
  fn place(&self, from: &str) -> Option<PathBuf> {
    let (lib, file) = from.split_once(':')?;
    if lib != "surface" {
      return self.libraries.iter().find(|l| l.name == lib).map(|l| Path::new(l.at).join(file));
    }
    let mine = self.own.as_ref().is_some_and(|own| {
      Path::new(file).strip_prefix("runtime/behaviours").ok().is_some_and(|n| own.join(n).exists())
        || (file == "runtime/core/island.ts" && own.join("island.ts").exists())
    });
    (!mine).then(|| Path::new(FRAMEWORK).join(file))
  }
  fn serves(&self, r: &Ready) -> bool {
    r.needs.iter().all(|n| self.shared.contains(n.as_str()))
  }
  fn fresh(&mut self, r: &Ready) -> bool {
    r.from.iter().all(|(f, d)| self.place(f).and_then(|p| self.digests.of(&p)) == Some(d.as_str()))
  }
}

fn needs(m: &ChunkMeta) -> BTreeSet<String> {
  m.imports.iter().filter_map(|i| i.strip_prefix("@surface/")).filter(|n| *n != "core").map(String::from).collect()
}

pub fn make(c: &Config, p: &Places, want: &Wanted, work: &Path) -> Result<(Code, BTreeSet<String>), String> {
  let own = c.behaviours.as_ref().map(|b| p.at(b));
  let mut sources = Sources {
    libraries: &p.libraries,
    own: own.clone(),
    shared: c.modules.wanted.iter().map(String::as_str).collect(),
    digests: Digests::default(),
  };
  let mut code = Code::new();
  let mut needed = BTreeSet::new();
  let ours = read(&Path::new(FRAMEWORK).join("runtime"));
  let mut take = |name: &str, r: Option<&Ready>, whole: bool| {
    r.filter(|r| (whole || sources.serves(r)) && sources.fresh(r))
      .map(|r| {
        code.insert(name.into(), r.code.clone());
        needed.extend(r.needs.iter().cloned());
      })
      .is_some()
  };
  let mut left = Wanted::default();
  for (n, always) in &want.cores {
    if !take(n, ours.get(&named(always)), true) {
      left.cores.insert(n.clone(), always.clone());
    }
  }
  for (n, at) in &want.framework {
    if !take(n, ours.get(n), true) {
      left.framework.insert(n.clone(), at.clone());
    }
  }
  let libraries: Vec<_> = p.libraries.iter().map(|l| (std::fs::canonicalize(l.at).unwrap_or(l.at.into()), read(Path::new(l.at)))).collect();
  for (n, at) in &want.app {
    let r = libraries.iter().find(|l| at.starts_with(&l.0)).and_then(|l| l.1.get(n));
    if !take(n, r, false) {
      left.app.insert(n.clone(), at.clone());
    }
  }
  if !left.cores.is_empty() || !left.framework.is_empty() || !left.app.is_empty() {
    let (fw, ap) = run_async(async { tokio::try_join!(framework(&left, work), app(&left.app, &c.modules.wanted, own.as_deref(), work)) })?;
    for m in fw.1.values().chain(ap.1.values()) {
      needed.extend(needs(m));
    }
    code.extend(fw.0);
    code.extend(ap.0);
  }
  Ok((code, needed))
}

async fn framework(want: &Wanted, work: &Path) -> Result<Bundle, String> {
  let any_surface: External = Arc::new(|s: &str| s.starts_with("@surface/"));
  let cores = async {
    if want.cores.is_empty() {
      return Ok(Bundle::default());
    }
    let mut entries = BTreeMap::new();
    for (n, always) in &want.cores {
      let all: String = std::iter::once("core")
        .chain(always.iter().map(String::as_str))
        .map(|n| format!("export * from {:?};\n", module(n).display().to_string()))
        .collect();
      let at = work.join(format!("{n}.core.js"));
      std::fs::write(&at, all).map_err(|e| e.to_string())?;
      entries.insert(n.clone(), at);
    }
    let alias = vec![("@surface/core$".into(), vec![Some(module("core").display().to_string())])];
    let mut others = BTreeSet::new();
    for f in std::fs::read_dir(core()).map_err(|e| e.to_string())?.flatten() {
      if let Some(n) = f.file_name().to_str().and_then(|s| s.strip_suffix(".ts"))
        && n != "core"
      {
        others.insert(n.to_string());
      }
    }
    let ext: External = Arc::new(move |s: &str| s.strip_prefix("@surface/").is_some_and(|n| others.contains(n)));
    bundle(&entries, ext, alias, work).await
  };
  let ((mut code, mut meta), (c, m)) = tokio::try_join!(bundle(&want.framework, any_surface, Vec::new(), work), cores)?;
  code.extend(c);
  meta.extend(m);
  Ok((code, meta))
}

async fn app(entries: &BTreeMap<String, PathBuf>, shared: &[String], own: Option<&Path>, work: &Path) -> Result<Bundle, String> {
  if entries.is_empty() {
    return Ok(Default::default());
  }
  let allowed: BTreeSet<String> = std::iter::once("core".to_string()).chain(shared.iter().cloned()).collect();
  let mut at: BTreeMap<String, PathBuf> = BTreeMap::from([(COPIED.to_string(), module(COPIED))]);
  for dir in [Some(Path::new(FRAMEWORK).join("runtime/behaviours")), own.map(Path::to_path_buf)].into_iter().flatten() {
    for f in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().map(|f| f.path()) {
      if f.extension().is_some_and(|e| e == "ts")
        && let Some(n) = f.file_stem()
      {
        at.insert(n.to_string_lossy().into_owned(), f.clone());
      }
    }
  }
  let alias: Alias = at
    .into_iter()
    .filter(|(n, _)| !allowed.contains(n))
    .map(|(n, f)| (format!("@surface/{n}$"), vec![Some(f.display().to_string())]))
    .collect();
  let ext: External = Arc::new(move |s: &str| s.strip_prefix("@surface/").is_some_and(|n| allowed.contains(n)));
  bundle(entries, ext, alias, work).await
}

fn run_async<F, T>(future: F) -> T
where
  F: Future<Output = T> + Send,
  T: Send,
{
  if let Ok(handle) = tokio::runtime::Handle::try_current()
    && handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
  {
    return tokio::task::block_in_place(|| handle.block_on(future));
  }
  std::thread::scope(|s| {
    s.spawn(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime").block_on(future))
      .join()
      .expect("bundler thread")
  })
}

async fn bundle(entries: &BTreeMap<String, PathBuf>, external: External, alias: Alias, work: &Path) -> Result<Bundle, String> {
  if entries.is_empty() {
    return Ok(Default::default());
  }
  let work = work.to_path_buf();
  let tasks: Vec<(String, PathBuf)> = entries.iter().map(|(n, p)| (n.clone(), p.clone())).collect();
  let built = try_join_all(tasks.into_iter().map(|(name, entry)| {
    let external = Arc::clone(&external);
    let alias = alias.clone();
    let work = work.clone();
    async move { bundle_one(name, entry, external, alias, work).await }
  }))
  .await?;
  let mut code = Code::new();
  let mut meta = BTreeMap::new();
  for (name, text, chunk) in built {
    code.insert(name.clone(), text);
    meta.insert(name, chunk);
  }
  Ok((code, meta))
}

async fn bundle_one(
  name: String,
  entry: PathBuf,
  external: External,
  alias: Alias,
  work: PathBuf,
) -> Result<(String, String, ChunkMeta), String> {
  let mut bundler = Bundler::new(BundlerOptions {
    input: Some(vec![InputItem { name: Some(name.clone()), import: entry.display().to_string() }]),
    cwd: Some(work),
    platform: Some(Platform::Browser),
    format: Some(OutputFormat::Esm),
    minify: Some(RawMinifyOptions::Bool(true)),
    code_splitting: Some(CodeSplittingMode::Bool(false)),
    log_level: Some(LogLevel::Silent),
    tsconfig: Some(TsConfig::Auto(false)),
    module_types: Some([(".js".into(), ModuleType::Ts)].into_iter().collect()),
    transform: Some(BundlerTransformOptions {
      target: Some(Either::Right(TARGETS.iter().map(|t| (*t).into()).collect())),
      ..Default::default()
    }),
    external: Some(IsExternal::Fn(Some(Arc::new(move |spec, _, _| {
      let yes = external(spec);
      Box::pin(async move { Ok(yes) })
    })))),
    resolve: Some(ResolveOptions { alias: (!alias.is_empty()).then_some(alias), ..Default::default() }),
    ..Default::default()
  })
  .map_err(|e| explained(&e.into_vec()))?;

  let output = bundler.generate().await.map_err(|e| explained(&e.into_vec()))?;
  let unresolved: Vec<BuildDiagnostic> = output.warnings.into_iter().filter(|w| matches!(w.kind(), EventKind::UnresolvedImport)).collect();
  if !unresolved.is_empty() {
    return Err(explained(&unresolved));
  }
  let chunk = output
    .assets
    .into_iter()
    .find_map(|a| match a {
      Output::Chunk(c) => Some(c),
      Output::Asset(_) => None,
    })
    .ok_or_else(|| format!("rolldown emitted no chunk for {name}"))?;
  let inputs = chunk.modules.keys.iter().map(|id| PathBuf::from(id.as_str())).collect();
  let imports = chunk.imports.iter().chain(&chunk.dynamic_imports).map(|s| s.to_string()).collect();
  Ok((name, chunk.code.clone(), ChunkMeta { inputs, imports }))
}

fn explained(diagnostics: &[BuildDiagnostic]) -> String {
  let mut lines = Vec::new();
  let mut lost = BTreeSet::new();
  for d in diagnostics {
    lines.push(d.to_string());
    if let Some(exp) = d.exporter()
      && let Some(n) = exp.strip_prefix("@surface/")
    {
      lost.insert(n.to_string());
    }
  }
  for n in lost {
    if module(&n).exists() {
      lines.push(format!("add \"{n}\" to modules.wanted in surface.json"));
    } else {
      lines.push(format!("there is no @surface/{n}"));
    }
  }
  lines.join("\n")
}

static PREBUILD_ID: AtomicU64 = AtomicU64::new(0);

#[doc(hidden)]
pub fn weight(code: &str) -> usize {
  brotli(code.as_bytes()).len()
}

#[doc(hidden)]
pub fn ready(root: &Path) -> BTreeMap<String, String> {
  read(root).into_iter().map(|(name, r)| (name, r.code)).collect()
}

#[doc(hidden)]
pub fn prebuild(libraries: &[Library], write: bool) -> Result<Vec<PathBuf>, String> {
  let id = PREBUILD_ID.fetch_add(1, Ordering::Relaxed);
  let work = std::env::temp_dir().join(format!("surface-prebuild-{}-{id}", std::process::id()));
  std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
  let work = std::fs::canonicalize(&work).map_err(|e| e.to_string())?;
  let made = built(libraries, &work);
  let _ = std::fs::remove_dir_all(&work);
  let mut changed = vec![];
  for (root, built) in made? {
    let (at, text) = (root.join(BUILT), serde_json::to_string_pretty(&built).unwrap() + "\n");
    if std::fs::read_to_string(&at).ok().as_ref() == Some(&text) {
      continue;
    }
    if write {
      std::fs::write(&at, text).map_err(|e| e.to_string())?
    }
    changed.push(at);
  }
  Ok(changed)
}

fn built(libraries: &[Library], work: &Path) -> Result<Vec<(PathBuf, Built)>, String> {
  let home = std::fs::canonicalize(FRAMEWORK).map_err(|e| e.to_string())?;
  let roots: Vec<(String, PathBuf)> = std::iter::once(Ok(("surface".to_string(), home.clone())))
    .chain(libraries.iter().map(|l| std::fs::canonicalize(l.at).map(|p| (l.name.to_string(), p))))
    .collect::<Result<_, _>>()
    .map_err(|e| e.to_string())?;
  let mut digests = Digests::default();
  let mut made = |(code, meta): Bundle, keys: &BTreeMap<String, String>| -> Built {
    code
      .into_iter()
      .map(|(n, code)| {
        let m = meta.get(&n).expect("rolldown names every output");
        let from = m
          .inputs
          .iter()
          .filter_map(|f| std::fs::canonicalize(f).ok())
          .filter_map(|f| {
            let (n, r) = roots.iter().filter(|r| f.starts_with(&r.1)).max_by_key(|r| r.1.as_os_str().len())?;
            let rel = f.strip_prefix(r).ok()?.to_string_lossy().replace('\\', "/");
            Some((format!("{n}:{rel}"), digests.of(&f)?.to_string()))
          })
          .collect();
        let needs = needs(m);
        (keys.get(&n).cloned().unwrap_or(n), Ready { from, needs, code })
      })
      .collect()
  };
  let sets: [Vec<String>; 4] = [vec![], vec!["back".into()], ["links", "forms"].map(String::from).into(), ALWAYS.map(String::from).into()];
  let keys: BTreeMap<String, String> = sets.iter().enumerate().map(|(i, s)| (format!("set{i}"), named(s))).collect();
  let mut framework_files: BTreeMap<String, PathBuf> = std::fs::read_dir(core())
    .map_err(|e| e.to_string())?
    .flatten()
    .filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".ts")?.to_string()))
    .filter(|n| n != "core" && n != COPIED)
    .map(|n| (n.clone(), module(&n)))
    .collect();
  framework_files.extend(dev());
  let want = Wanted {
    cores: sets.into_iter().enumerate().map(|(i, s)| (format!("set{i}"), s)).collect(),
    framework: framework_files,
    app: BTreeMap::new(),
  };
  let shared: Vec<String> = WANTED.iter().map(|s| s.to_string()).collect();
  let mut lib_entries = Vec::with_capacity(roots.len() - 1);
  for (_, root) in &roots[1..] {
    let files = surface_view::Files::load(std::slice::from_ref(root)).map_err(|f| crate::check::list(&f))?;
    let entries: BTreeMap<String, PathBuf> = files
      .0
      .iter()
      .filter(|(n, _)| files.island(n))
      .filter_map(|(n, f)| {
        let stem = n.strip_suffix(".ts")?;
        Some(std::fs::canonicalize(&f.path).map(|p| (stem.to_string(), p)))
      })
      .collect::<Result<_, _>>()
      .map_err(|e| e.to_string())?;
    lib_entries.push((root.clone(), entries));
  }
  let (fw, libs) = run_async(async {
    let libs = try_join_all(
      lib_entries.iter().map(|(root, entries)| async { Ok::<_, String>((root.clone(), app(entries, &shared, None, work).await?)) }),
    );
    tokio::try_join!(framework(&want, work), libs)
  })?;
  let mut all = vec![(home.join("runtime"), made(fw, &keys))];
  for (root, bundle) in libs {
    all.push((root, made(bundle, &BTreeMap::new())));
  }
  Ok(all)
}

pub fn types(c: &Config, p: &Places, dev: bool) -> Result<(), String> {
  let real = |f: PathBuf| std::fs::canonicalize(&f).unwrap_or(f).join("*").display().to_string();
  let dirs: Vec<String> = [c.behaviours.as_ref().map(|b| p.at(b)), Some(core()), Some(Path::new(FRAMEWORK).join("runtime/behaviours"))]
    .into_iter()
    .flatten()
    .map(real)
    .collect();
  let made = serde_json::json!({"compilerOptions": {"strict": true, "noUncheckedIndexedAccess": true, "noUnusedLocals": true, "noUnusedParameters": true, "verbatimModuleSyntax": true, "erasableSyntaxOnly": true, "noEmit": true, "target": "es2024", "module": "esnext", "moduleResolution": "bundler", "allowImportingTsExtensions": true, "lib": ["es2024", "dom", "dom.iterable"], "types": [], "paths": {"@surface/*": dirs}}});
  let dir = if dev { p.build.parent().unwrap_or(&p.build) } else { &p.build };
  std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
  std::fs::write(dir.join("tsconfig.json"), serde_json::to_string_pretty(&made).unwrap() + "\n").map_err(|e| e.to_string())
}
