use crate::{
    Config, Page,
    store::{Soon, Store},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};
use surface_view::{
    digest,
    ir::{Plan, Sends},
};

/// Everything a running server and the next release need to know about this one.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Release {
    pub id: String,
    pub files: BTreeMap<String, String>,
    pub imports: BTreeMap<String, String>,
    pub forms: Vec<Sends>,
    /** The typeface most text is in, which a page asks for before its stylesheet has named it. */
    #[serde(default)]
    pub face: Option<String>,
}

impl Release {
    pub fn new(
        files: BTreeMap<String, String>,
        imports: BTreeMap<String, String>,
        forms: Vec<Sends>,
        face: Option<String>,
        views: &str,
    ) -> Release {
        let mut r = Release { id: String::new(), files, imports, forms, face };
        r.id = digest(format!("{views}{}", serde_json::to_string(&r).unwrap()).as_bytes());
        r
    }
    pub fn script(&self, name: &str) -> Option<String> {
        self.files.get(&format!("{name}.js")).map(|f| format!("/assets/{f}"))
    }
    pub fn read(build: &Path) -> Result<Release, String> {
        let at = build.join("release.json");
        std::fs::read(&at)
            .map_err(|e| format!("{}: {e}. Run `build` first", at.display()))
            .and_then(|b| serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", at.display())))
    }
    /// The same action can be posted from several places, with different fields.
    fn accepts(&self) -> BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> {
        let mut o: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
        for f in &self.forms {
            let must: BTreeSet<&str> = f.fields.iter().filter(|x| *x.1).map(|x| x.0.as_str()).collect();
            let e = o.entry(&f.action).or_insert_with(|| (BTreeSet::new(), must.clone()));
            e.0.extend(f.fields.keys().map(String::as_str));
            e.1.retain(|m| must.contains(m));
        }
        o
    }
}

/// The form of `views.json`. MUST change whenever a program could misread one made before.
const MADE: u32 = 1;

#[derive(Serialize, Deserialize)]
pub struct Compiled {
    #[serde(default)]
    made: u32,
    pub config: Config,
    pub plans: Vec<Plan>,
    pub texts: Vec<Plan>,
    #[serde(default)]
    pub letters: BTreeMap<String, String>,
    types: BTreeMap<String, String>,
}
impl Compiled {
    #[cfg(feature = "tools")]
    pub fn write(c: &Config, b: &crate::check::Checked, build: &Path) -> Result<(), String> {
        #[derive(Serialize)]
        struct Out<'a> {
            made: u32,
            config: &'a Config,
            plans: &'a [Plan],
            texts: &'a [Plan],
            letters: &'a BTreeMap<String, String>,
            types: &'a BTreeMap<String, String>,
        }
        let made = Out { made: MADE, config: c, plans: &b.plans, texts: &b.texts, letters: &b.letters, types: &b.types };
        std::fs::write(build.join("views.json"), serde_json::to_vec(&made).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        Compiled::read(build).map(|_| ())
    }
    pub fn read(build: &Path) -> Result<Compiled, String> {
        let at = build.join("views.json");
        std::fs::read(&at).map_err(|e| format!("{}: {e}. Run `build` first", at.display())).and_then(|b| {
            #[derive(Deserialize)]
            struct Mark {
                #[serde(default)]
                made: u32,
            }
            let mark: Mark = serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", at.display()))?;
            if mark.made != MADE {
                return Err(format!("{}: another version of the framework made this build. Run `build` again", at.display()));
            }
            serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", at.display()))
        })
    }
    /// Views are compiled for the types they were given, so a program with others cannot use them.
    pub fn fits(&self, pages: &[Page]) -> Result<(), String> {
        let bad: Vec<_> = pages.iter().filter(|p| self.types.get(p.name) != Some(&p.mark())).map(|p| p.name).collect();
        if bad.is_empty() {
            Ok(())
        } else {
            Err(format!("the last build does not fit this program: the data of {} has changed. Run `build` again", bad.join(", ")))
        }
    }
}

/// What a page from `old` could still send that `new` no longer takes.
pub fn breaks(old: &Release, new: &Release, accepted: &[String]) -> Vec<String> {
    let now = new.accepts();
    let mut out = vec![];
    for (action, (sent, _)) in old.accepts() {
        let Some((take, must)) = now.get(action) else {
            out.push(format!("{action} is gone"));
            continue;
        };
        out.extend(sent.difference(take).filter(|n| !n.is_empty()).map(|n| format!("{action} no longer takes `{n}`")));
        out.extend(must.difference(&sent).map(|n| format!("{action} now requires `{n}`")));
    }
    out.retain(|x| !accepted.contains(x));
    out
}

/// A program that has just started may not reach the network yet, and publishing can afford to wait for it.
async fn patient<'a, T>(ask: impl Fn() -> Soon<'a, T>) -> Result<T, String> {
    for wait in [250, 500, 1000, 2000] {
        if let Ok(x) = ask().await {
            return Ok(x);
        }
        tokio::time::sleep(Duration::from_millis(wait)).await;
    }
    ask().await.map_err(|e| format!("the store did not answer: {e}"))
}

pub async fn publish(r: &Release, build: &Path, store: &dyn Store, accepted: &[String]) -> Result<String, String> {
    if let Some(old) = patient(|| store.get("releases/latest.json")).await? {
        let old: Release = serde_json::from_slice(&old).map_err(|e| format!("releases/latest.json: {e}"))?;
        let bad = breaks(&old, r, accepted);
        if !bad.is_empty() {
            return Err(format!(
                "pages from release {} are still open, and they would fail:\n  {}\nkeep taking the old form, or add the line to accepts in surface.json and build again",
                old.id,
                bad.join("\n  ")
            ));
        }
    }
    let mut sent = 0;
    for f in r.files.values().flat_map(|f| [f.clone(), format!("{f}.br")]) {
        let Ok(bytes) = std::fs::read(build.join("assets").join(&f)) else { continue };
        let key = format!("assets/{f}");
        match patient(|| store.get(&key)).await? {
            Some(b) if b == bytes || f.ends_with(".br") => {}
            Some(_) => return Err(format!("the store has a different {f}. A published name never changes")),
            None => {
                patient(|| store.put(&key, &bytes)).await?;
                sent += 1
            }
        }
    }
    let text = serde_json::to_vec_pretty(r).unwrap();
    for k in [format!("releases/{}.json", r.id), "releases/latest.json".into()] {
        patient(|| store.put(&k, &text)).await?
    }
    Ok(format!("release {} is published, {sent} new files", r.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use surface_view::Ty;
    fn release(forms: &[(&str, &[(&str, bool)])]) -> Release {
        Release {
            forms: forms
                .iter()
                .map(|(a, f)| Sends { action: a.to_string(), fields: f.iter().map(|x| (x.0.to_string(), x.1)).collect() })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_new_release_has_to_take_what_open_pages_send() {
        let old = release(&[("/ship", &[("reason", true), ("at", false)]), ("/hold", &[])]);
        assert!(breaks(&old, &release(&[("/ship", &[("reason", true), ("at", false), ("zone", false)]), ("/hold", &[])]), &[]).is_empty());
        let new = release(&[("/ship", &[("reason", true), ("zone", true)])]);
        assert_eq!(breaks(&old, &new, &[]), ["/hold is gone", "/ship no longer takes `at`", "/ship now requires `zone`"]);
        assert_eq!(breaks(&old, &new, &["/hold is gone".into()]).len(), 2);
    }
    #[test]
    fn a_field_only_one_form_requires_is_not_required() {
        let old = release(&[("/act", &[])]);
        assert!(breaks(&old, &release(&[("/act", &[("reason", true)]), ("/act", &[])]), &[]).is_empty());
    }
    #[test]
    fn a_build_fits_only_a_program_with_the_same_data() {
        let page = |ty| Page { name: "home", ty, shared: false, letter: false };
        let read = |v| Ty::read("Home", &v).unwrap();
        let of = |p: &Page| {
            Compiled { made: MADE, config: serde_json::from_value(serde_json::json!({"sources": [], "modules": {"always": [], "wanted": []}, "reader": {"language": "en-AU", "zone": "UTC", "follow": false}})).unwrap(), plans: vec![], letters: BTreeMap::new(), texts: vec![], types: [("home".to_string(), p.mark())].into() }
        };
        let (old, new) = (page(read(serde_json::json!({"n": "number"}))), page(read(serde_json::json!({"n": "text"}))));
        assert!(of(&old).fits(&[old]).is_ok());
        assert!(of(&page(read(serde_json::json!({"n": "number"})))).fits(&[new]).unwrap_err().contains("home"));
    }

    struct Asleep {
        calls: std::sync::atomic::AtomicUsize,
        until: usize,
    }
    impl Store for Asleep {
        fn get<'a>(&'a self, _: &'a str) -> Soon<'a, Option<Vec<u8>>> {
            Box::pin(async {
                if self.calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < self.until {
                    Err(std::io::Error::other("refused"))
                } else {
                    Ok(None)
                }
            })
        }
        fn put<'a>(&'a self, _: &'a str, _: &'a [u8]) -> Soon<'a, ()> {
            Box::pin(async { Ok(()) })
        }
    }
    #[tokio::test(start_paused = true)]
    async fn publishing_waits_for_a_store_that_is_not_there_yet() {
        let publish = async |until| publish(&release(&[]), Path::new("."), &Asleep { calls: 0.into(), until }, &[]).await;
        assert!(publish(3).await.unwrap().contains("is published"));
        assert_eq!(publish(99).await.unwrap_err(), "the store did not answer: refused");
    }
}
