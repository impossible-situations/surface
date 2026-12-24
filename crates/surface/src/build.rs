use crate::{
    Config, Places,
    check::{self, Checked},
    release::{Compiled, Release},
    scripts::{self, Wanted, module},
};
use std::{collections::BTreeMap, path::PathBuf};
use surface_view::{hashed, script};

/// Browser modules share one set of names, whoever wrote them.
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
fn brotli(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    brotli::BrotliCompress(
        &mut &*bytes,
        &mut out,
        &brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 22, size_hint: bytes.len(), ..Default::default() },
    )
    .expect("memory takes what is written to it");
    out
}
/// In a debug build this is slow enough to be worth every core.
fn each<T: Sync, R: Send>(all: &[T], make: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        std::iter::from_fn(|| {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            all.get(i).map(|x| (i, make(x)))
        })
        .collect::<Vec<_>>()
    };
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        (0..std::thread::available_parallelism().map_or(4, |n| n.get()))
            .map(|_| s.spawn(work))
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|t| t.join().expect("compressing does not panic"))
            .collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// `own` is what the stylesheet carries for one view alone, compressed.
pub struct Sizes {
    files: BTreeMap<String, (usize, usize)>,
    own: BTreeMap<String, usize>,
}
/// The budget for `own`.
const OWN: &str = "one view's styles";

/// Writes hashed files and the release that names them. `scripts` false skips the bundler's work on types only.
pub fn build(c: &Config, p: &Places, b: &Checked, dev: bool) -> Result<(Release, Sizes), String> {
    let io = |e: std::io::Error| e.to_string();
    let (work, out) = (p.build.join("modules"), p.build.join("assets"));
    let _ = std::fs::remove_dir_all(&work);
    for d in [&work, &out] {
        std::fs::create_dir_all(d).map_err(io)?
    }
    let put = |n: String, t: &str| std::fs::write(work.join(n), t).map_err(io);

    for n in &c.modules.wanted {
        if !module(n).exists() {
            return Err(format!("surface.json: there is no module `{n}`"));
        }
    }
    let mut entries = Entries { taken: BTreeMap::new(), want: Wanted::default() };
    for (kind, always) in
        std::iter::once(("core".to_string(), &c.modules.always)).chain(c.modules.kinds.iter().map(|(k, a)| (format!("core.{k}"), a)))
    {
        for n in always {
            if !module(n).exists() {
                return Err(format!("surface.json: there is no module `{n}`"));
            }
        }
        entries.claim(&kind, module("core").with_extension(&kind))?;
        entries.want.cores.insert(kind, always.clone());
    }
    let mut imports = BTreeMap::from([("@surface/core".to_string(), "core.js".to_string())]);
    for n in &c.modules.wanted {
        entries.framework(n, module(n))?;
        imports.insert(format!("@surface/{n}"), format!("{n}.js"));
    }
    let offered: Vec<_> = c.themes.iter().map(|t| p.at(t)).collect();
    let wanted =
        |k: &str, f: &surface_view::File| b.plans.iter().any(|p| p.islands.contains(k)) || offered.iter().any(|t| f.path.starts_with(t));
    for (n, f) in &b.files.0 {
        let Some(k) = n.strip_suffix(".ts") else { continue };
        if b.files.text(n).contains("island(\"") && wanted(k, f) {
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
        for n in ["dev", "sheet"] {
            entries.framework(&format!("surface.{n}"), module("core").with_file_name(format!("../dev/{n}.ts")))?;
        }
    }

    let work = std::fs::canonicalize(&work).map_err(io)?;
    let made: BTreeMap<String, String> = scripts::make(c, p, &entries.want, &work)?
        .into_iter()
        .map(|(n, t)| (format!("{n}.js"), t))
        .chain([("app.css".to_string(), b.css.clone())])
        .collect();
    let small: BTreeMap<&str, Vec<u8>> = if dev {
        BTreeMap::new()
    } else {
        {
            let all: Vec<_> = made.iter().collect();
            all.iter().map(|x| x.0.as_str()).zip(each(&all, |x| brotli(x.1.as_bytes()))).collect()
        }
    };
    let own: BTreeMap<String, usize> = if dev {
        BTreeMap::new()
    } else {
        {
            let all: Vec<_> = check::without_each(b).into_iter().collect();
            all.iter()
                .map(|x| x.0.clone())
                .zip(each(&all, |x| small["app.css"].len().saturating_sub(brotli(x.1.as_bytes()).len())))
                .collect()
        }
    };
    scripts::types(c, p)?;

    let (mut files, mut sizes) = (BTreeMap::new(), BTreeMap::new());
    let mut keep = |n: &str, bytes: &[u8]| -> Result<(), String> {
        let real = hashed(n, bytes);
        let to = out.join(&real);
        if !to.exists() {
            std::fs::write(&to, bytes).map_err(io)?
        }
        files.insert(n.to_string(), real);
        Ok(())
    };
    for (n, t) in &made {
        keep(n, t.as_bytes())?;
        sizes.insert(n.clone(), (t.len(), small.get(n.as_str()).map_or(0, Vec::len)));
    }
    for n in b.assets.keys() {
        let f = &b.files.0[n].bytes;
        keep(n, f)?;
        sizes.insert(n.clone(), (f.len(), 0));
    }
    let over: Vec<String> = c
        .budgets
        .iter()
        .filter_map(|(n, most)| {
            let (_, br) = sizes.get(n)?;
            (!dev && br > most).then(|| format!("{n} is {br} bytes compressed, over its budget of {most}"))
        })
        .collect();
    let over: Vec<String> = over
        .into_iter()
        .chain(own.iter().filter(|(_, n)| c.budgets.get(OWN).is_some_and(|most| *n > most)).map(|(v, n)| {
            format!("{v} adds {n} bytes to the stylesheet that no other view uses, over the budget of {} for {OWN}", c.budgets[OWN])
        }))
        .collect();
    if !over.is_empty() {
        return Err(over.join("\n"));
    }

    let views: String = b.files.0.iter().filter(|(n, _)| n.contains(".view.")).map(|(_, f)| surface_view::digest(&f.bytes)).collect();
    let imports = imports.into_iter().map(|(k, f)| (k, format!("/assets/{}", files[&f]))).collect();
    let face = b.files.text(surface_view::FACES).split("url(\"/assets/").nth(1).and_then(|f| f.split('"').next()).map(String::from);
    let r = Release::new(files, imports, b.plans.iter().flat_map(|p| p.sends.clone()).collect(), face, &views);
    if !dev {
        let kept: Vec<String> = r.files.values().cloned().collect();
        for f in std::fs::read_dir(&out).map_err(io)?.flatten() {
            if !kept.contains(&f.file_name().to_string_lossy().into_owned()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
        let bare: Vec<PathBuf> =
            kept.iter().filter(|f| !f.ends_with(".woff2")).map(|f| out.join(f)).filter(|f| !beside(f).exists()).collect();
        for (f, small) in bare.iter().zip(each(&bare, |f| std::fs::read(f).map(|b| brotli(&b)))) {
            std::fs::write(beside(f), small.map_err(io)?).map_err(io)?
        }
    }
    if !dev {
        Compiled::write(c, b, &p.build)?
    }
    std::fs::write(p.build.join("release.json"), serde_json::to_vec_pretty(&r).unwrap()).map_err(io)?;
    Ok((r, Sizes { files: sizes, own }))
}

fn beside(f: &std::path::Path) -> PathBuf {
    PathBuf::from(format!("{}.br", f.display()))
}

impl Sizes {
    pub fn print(&self, c: &Config) {
        println!("{}{}", format!("{:>31}", "bytes"), format!("{:>8}", "brotli"));
        let is = |n: &str, l: &[String]| l.iter().any(|m| n == format!("{m}.js"));
        let groups: [(&str, Box<dyn Fn(&str) -> bool>); 4] = [
            ("on every page", Box::new(|n| n.starts_with("core.") || n == "app.css")),
            ("modules, when wanted", Box::new(|n| is(n, &c.modules.wanted))),
            (
                "views and islands",
                Box::new(|n| n.ends_with(".js") && !n.starts_with("core.") && !n.starts_with("surface.") && !is(n, &c.modules.wanted)),
            ),
            ("other files", Box::new(|n| !n.ends_with(".js") && n != "app.css")),
        ];
        for (g, f) in groups {
            println!("{g}");
            for (n, (raw, br)) in self.files.iter().filter(|x| f(x.0)) {
                println!(
                    "  {n:<22}{raw:>7}{:>8}{}",
                    if *br == 0 { "-".into() } else { br.to_string() },
                    c.budgets.get(n).map(|b| format!("  of {b}")).unwrap_or_default()
                )
            }
        }
        let mut own: Vec<_> = self.own.iter().filter(|x| *x.1 > 0).collect();
        own.sort_by(|a, b| b.1.cmp(a.1));
        println!("in app.css for one view alone");
        for (n, br) in own {
            println!("  {n:<22}{:>7}{br:>8}{}", "-", c.budgets.get(OWN).map(|b| format!("  of {b}")).unwrap_or_default())
        }
    }
}
