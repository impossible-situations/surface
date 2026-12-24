use crate::{ALWAYS, Config, FRAMEWORK, Library, Places, WANTED};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Command,
};
use surface_view::digest;

const TARGET: &str = "--target=chrome123,firefox128,safari17.5";
/// Modules that hold no state, so whatever imports one carries its own copy. Any other is fetched once and shared.
const COPIED: [&str; 2] = ["island", "toast"];
const BUILT: &str = "built.json";

pub type Code = BTreeMap<String, String>;

/// A script that travels already built, and is used only while everything it was built from is unchanged.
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

fn core() -> PathBuf {
    Path::new(FRAMEWORK).join("runtime/core")
}
pub fn module(name: &str) -> PathBuf {
    core().join(format!("{name}.ts"))
}
fn of(from: &Path) -> Option<String> {
    std::fs::read(from).ok().map(|b| digest(&b))
}
fn named(always: &[String]) -> String {
    format!("core {}", always.join(" "))
}
fn read(root: &Path) -> Built {
    std::fs::read(root.join(BUILT)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

struct Shelf<'a> {
    libraries: &'a [Library],
    own: Option<PathBuf>,
    shared: BTreeSet<&'a str>,
}
impl Shelf<'_> {
    fn place(&self, from: &str) -> Option<PathBuf> {
        let (lib, file) = from.split_once(':')?;
        if lib != "surface" {
            return self.libraries.iter().find(|l| l.name == lib).map(|l| Path::new(l.at).join(file));
        }
        let mine =
            Path::new(file).strip_prefix("runtime/behaviours").ok().zip(self.own.as_ref()).is_some_and(|(n, own)| own.join(n).exists());
        (!mine).then(|| Path::new(FRAMEWORK).join(file))
    }
    fn serves(&self, r: &Ready) -> bool {
        r.needs.iter().all(|n| self.shared.contains(n.as_str()))
    }
    fn fresh(&self, r: &Ready) -> bool {
        r.from.iter().all(|(f, d)| self.place(f).and_then(|p| of(&p)).as_ref() == Some(d))
    }
}

/// Every script a build needs. esbuild runs only for the ones that did not come ready.
pub fn make(c: &Config, p: &Places, want: &Wanted, work: &Path) -> Result<Code, String> {
    let own = c.behaviours.as_ref().map(|b| p.at(b));
    let shelf = Shelf { libraries: &p.libraries, own: own.clone(), shared: c.modules.wanted.iter().map(String::as_str).collect() };
    let mut code = Code::new();
    let ours = read(&Path::new(FRAMEWORK).join("runtime"));
    let mut take = |name: &str, r: Option<&Ready>, whole: bool| {
        r.filter(|r| shelf.fresh(r) && (whole || shelf.serves(r))).map(|r| code.insert(name.into(), r.code.clone())).is_some()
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
    let libraries: Vec<_> =
        p.libraries.iter().map(|l| (std::fs::canonicalize(l.at).unwrap_or(l.at.into()), read(Path::new(l.at)))).collect();
    for (n, at) in &want.app {
        let r = libraries.iter().find(|l| at.starts_with(&l.0)).and_then(|l| l.1.get(n));
        if !take(n, r, false) {
            left.app.insert(n.clone(), at.clone());
        }
    }
    let home = std::fs::canonicalize(&p.source).unwrap_or(p.source.clone());
    code.extend(framework(&home, &left, work)?.0);
    code.extend(app(&home, &left.app, &c.modules.wanted, own.as_deref(), work)?.0);
    Ok(code)
}

fn framework(home: &Path, want: &Wanted, work: &Path) -> Result<(Code, Meta), String> {
    let mut entries = want.framework.clone();
    for (n, always) in &want.cores {
        let all: String = std::iter::once("core")
            .chain(always.iter().map(String::as_str))
            .map(|n| format!("export * from {:?};\n", module(n).display().to_string()))
            .collect();
        let at = work.join(format!("{n}.core.js"));
        std::fs::write(&at, all).map_err(|e| e.to_string())?;
        entries.insert(n.clone(), at);
    }
    esbuild(home, &entries, &["--external:@surface/*".into()], work)
}

fn app(
    home: &Path,
    entries: &BTreeMap<String, PathBuf>,
    shared: &[String],
    own: Option<&Path>,
    work: &Path,
) -> Result<(Code, Meta), String> {
    let mut args: Vec<String> =
        std::iter::once("core").chain(shared.iter().map(String::as_str)).map(|n| format!("--external:@surface/{n}")).collect();
    let mut at: BTreeMap<String, PathBuf> = COPIED.iter().map(|n| (n.to_string(), module(n))).collect();
    for dir in [Some(Path::new(FRAMEWORK).join("runtime/behaviours")), own.map(Path::to_path_buf)].into_iter().flatten() {
        for f in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().map(|f| f.path()) {
            if f.extension().is_some_and(|e| e == "ts")
                && let Some(n) = f.file_stem()
            {
                at.insert(n.to_string_lossy().into_owned(), f.clone());
            }
        }
    }
    args.extend(at.into_iter().filter(|(n, _)| !shared.contains(n)).map(|(n, f)| format!("--alias:@surface/{n}={}", f.display())));
    esbuild(home, entries, &args, work)
}

#[derive(Deserialize, Default)]
struct Meta {
    outputs: BTreeMap<String, Output>,
}
#[derive(Deserialize)]
struct Output {
    inputs: BTreeMap<String, serde::de::IgnoredAny>,
    imports: Vec<Import>,
}
#[derive(Deserialize)]
struct Import {
    path: String,
}

fn find(home: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "esbuild.cmd" } else { "esbuild" };
    let beside = |from: &Path| from.ancestors().map(|d| d.join("node_modules/.bin").join(name)).find(|f| f.exists());
    std::env::var_os("ESBUILD")
        .map(PathBuf::from)
        .or_else(|| beside(home))
        .or_else(|| beside(Path::new(FRAMEWORK)))
        .or_else(|| std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|f| f.exists()))
}

fn esbuild(home: &Path, entries: &BTreeMap<String, PathBuf>, args: &[String], work: &Path) -> Result<(Code, Meta), String> {
    if entries.is_empty() {
        return Ok(Default::default());
    }
    let own = || entries.keys().cloned().collect::<Vec<_>>().join(", ");
    let program = find(home).ok_or_else(|| {
        format!(
            "esbuild is not installed, and it builds the scripts written here: {}. Run `npm install --save-dev esbuild` in {}",
            own(),
            home.display()
        )
    })?;
    let (out, meta) = (work.join("out"), work.join("meta.json"));
    let o = Command::new(&program)
        .current_dir(work)
        .args(entries.iter().map(|(n, f)| format!("{n}={}", f.display())))
        .args([
            "--bundle",
            "--minify",
            "--format=esm",
            "--loader:.js=ts",
            "--log-level=error",
            "--color=false",
            TARGET,
            &format!("--outdir={}", out.display()),
            &format!("--metafile={}", meta.display()),
        ])
        .args(args)
        .output()
        .map_err(|e| format!("{} did not start: {e}", program.display()))?;
    if !o.status.success() {
        return Err(explained(&String::from_utf8_lossy(&o.stderr)));
    }
    let code = entries
        .keys()
        .map(|n| std::fs::read_to_string(out.join(format!("{n}.js"))).map(|t| (n.clone(), t)))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let meta = std::fs::read(&meta).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))?;
    Ok((code, meta))
}

fn explained(said: &str) -> String {
    let lost: BTreeSet<&str> = said.split("Could not resolve \"@surface/").skip(1).filter_map(|s| s.split('"').next()).collect();
    let help: String = lost
        .into_iter()
        .map(|n| {
            if module(n).exists() {
                format!("\nadd \"{n}\" to modules.wanted in surface.json")
            } else {
                format!("\nthere is no @surface/{n}")
            }
        })
        .collect();
    format!("{}{help}", said.trim())
}

/// Builds what the framework and these libraries ship ready, and says which files that changes. With `write` false they are left as they are.
#[doc(hidden)]
pub fn prebuild(libraries: &[Library], write: bool) -> Result<Vec<PathBuf>, String> {
    let work = std::env::temp_dir().join(format!("surface-prebuild-{}", std::process::id()));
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
    let from = |o: &Output| -> BTreeMap<String, String> {
        o.inputs
            .keys()
            .filter_map(|f| std::fs::canonicalize(work.join(f)).ok())
            .filter_map(|f| {
                let (n, r) = roots.iter().find(|r| f.starts_with(&r.1))?;
                Some((format!("{n}:{}", f.strip_prefix(r).unwrap().display()), of(&f)?))
            })
            .collect()
    };
    let ready = |(code, meta): (Code, Meta), keys: &BTreeMap<String, String>| -> Built {
        code.into_iter()
            .map(|(n, code)| {
                let o = meta
                    .outputs
                    .iter()
                    .find(|(k, _)| Path::new(k).file_name().is_some_and(|f| *f == *format!("{n}.js")))
                    .expect("esbuild names every output")
                    .1;
                let needs =
                    o.imports.iter().filter_map(|i| i.path.strip_prefix("@surface/")).filter(|n| *n != "core").map(String::from).collect();
                (keys.get(&n).cloned().unwrap_or(n), Ready { from: from(o), needs, code })
            })
            .collect()
    };
    let sets: [Vec<String>; 3] = [vec![], ["links", "forms"].map(String::from).into(), ALWAYS.map(String::from).into()];
    let keys: BTreeMap<String, String> = sets.iter().enumerate().map(|(i, s)| (format!("set{i}"), named(s))).collect();
    let mut framework_files: BTreeMap<String, PathBuf> = std::fs::read_dir(core())
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|f| f.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter(|n| n != "core" && !COPIED.contains(&n.as_str()))
        .map(|n| (n.clone(), module(&n)))
        .collect();
    for n in ["dev", "sheet"] {
        framework_files.insert(format!("surface.{n}"), core().join(format!("../dev/{n}.ts")));
    }
    let want = Wanted {
        cores: sets.into_iter().enumerate().map(|(i, s)| (format!("set{i}"), s)).collect(),
        framework: framework_files,
        app: BTreeMap::new(),
    };
    let mut all = vec![(home.join("runtime"), ready(framework(&home, &want, work)?, &keys))];
    let shared: Vec<String> = WANTED.iter().map(|s| s.to_string()).collect();
    for (_, root) in &roots[1..] {
        let files = surface_view::Files::load(std::slice::from_ref(root)).map_err(|f| crate::check::list(&f))?;
        let entries = files
            .0
            .iter()
            .filter(|(n, _)| n.ends_with(".ts") && files.text(n).contains("island(\""))
            .map(|(n, f)| std::fs::canonicalize(&f.path).map(|p| (n.trim_end_matches(".ts").to_string(), p)))
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        all.push((root.clone(), ready(app(&home, &entries, &shared, None, work)?, &BTreeMap::new())));
    }
    Ok(all)
}

/// Lets an editor and `tsc` read `@surface/…` in an app's own scripts, whose `tsconfig.json` extends this.
pub fn types(c: &Config, p: &Places) -> Result<(), String> {
    let real = |f: PathBuf| std::fs::canonicalize(&f).unwrap_or(f).join("*").display().to_string();
    let dirs: Vec<String> = [Some(core()), Some(Path::new(FRAMEWORK).join("runtime/behaviours")), c.behaviours.as_ref().map(|b| p.at(b))]
        .into_iter()
        .flatten()
        .map(real)
        .collect();
    let made = serde_json::json!({"compilerOptions": {"strict": true, "noEmit": true, "target": "es2024", "module": "esnext", "moduleResolution": "bundler", "allowImportingTsExtensions": true, "lib": ["es2024", "dom", "dom.iterable"], "types": [], "paths": {"@surface/*": dirs}}});
    std::fs::write(p.build.join("tsconfig.json"), serde_json::to_string_pretty(&made).unwrap() + "\n").map_err(|e| e.to_string())
}
