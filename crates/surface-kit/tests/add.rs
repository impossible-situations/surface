use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
use surface::view::Ty;
use surface::{Config, Page, Places, add::add, check};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Project {
    fn new(name: &str, page: &str) -> Project {
        let at = std::env::temp_dir().join(format!("surface-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        let p = Project(at);
        p.write("app/page.view.html", page);
        p
    }
    fn write(&self, n: &str, text: &str) {
        let f = self.0.join(n);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, text).unwrap()
    }
    fn has(&self, n: &str) -> bool {
        self.0.join(n).exists()
    }
    fn places(&self) -> Places {
        Places { source: self.0.clone(), build: self.0.join("build"), store: self.0.join("store"), libraries: vec![] }
    }
    fn check(&self, c: &Config) -> Result<String, String> {
        let page = Page { name: "page".into(), ty: Ty::read("Page", &json!({"name": "text"})).unwrap(), shared: false, letter: false };
        check::check(c, &self.places(), &[page]).map(|b| b.css).map_err(|f| check::list(&f))
    }
}
fn kit() -> PathBuf {
    surface_kit::KIT.at.into()
}
fn config(sources: &[&Path]) -> Config {
    serde_json::from_value(json!({"sources": sources, "kit": kit(), "modules": {"always": [], "wanted": ["patch", "overlay"]}, "reader": {"language": "en-AU", "zone": "UTC", "follow": false}})).unwrap()
}
const DIALOG: &str = "<main><Dialog><Dialog.Trigger>Open</Dialog.Trigger><Dialog.Content><Dialog.Header><Dialog.Title>{name}</Dialog.Title><Dialog.Close /></Dialog.Header></Dialog.Content></Dialog></main>";

#[test]
fn a_project_needs_no_kit() {
    let p = Project::new("bare", "<main><h1>{name}</h1><button>Go</button><input aria-label=\"Name\" name=\"n\"></main>");
    let css = p.check(&config(&[Path::new("app")])).unwrap();
    assert!(!css.contains("--") && !css.contains("margin"), "{css}");
}
#[test]
fn a_copied_component_brings_what_it_is_made_of_and_nothing_else() {
    let (p, c) = (Project::new("add", DIALOG), config(&[Path::new("app")]));
    assert!(p.check(&c).unwrap_err().contains("there is no component <Dialog>"));
    let said = add(&c, &p.places(), &["dialog".into()]).unwrap();
    for n in ["dialog/dialog.css", "button/button.css", "theme/tokens.css", "theme/icons.svg"] {
        assert!(p.has(&format!("app/ui/{n}")), "{n}: {said}")
    }
    for n in ["menu", "chip", "tip"] {
        assert!(!p.has(&format!("app/ui/{n}")), "{n}")
    }
    assert!(p.check(&c).unwrap().contains("dialog_root"));
    assert!(add(&c, &p.places(), &["dialog".into()]).unwrap_err().contains("already yours"));
    assert!(add(&c, &p.places(), &["dialgo".into()]).unwrap_err().contains("the kit has no `dialgo`"));
}
#[test]
fn a_project_with_tokens_of_its_own_is_told_which_are_missing() {
    let (p, c) = (Project::new("tokens", "<main><h1>{name}</h1></main>"), config(&[Path::new("app")]));
    p.write("app/tokens.css", ":root { --line: gray; }");
    let said = add(&c, &p.places(), &["chip".into()]).unwrap();
    assert!(said.contains("add these to your tokens.css") && !said.contains("--line:") && !p.has("app/ui/theme/tokens.css"), "{said}");
}
#[test]
fn a_project_with_icons_of_its_own_is_told_which_are_missing() {
    let (p, c) = (Project::new("icons", "<main><h1>{name}</h1></main>"), config(&[Path::new("app")]));
    p.write("app/icons.svg", "<svg><symbol id=\"check\"></symbol></svg>");
    let said = add(&c, &p.places(), &["dialog".into(), "check".into()]).unwrap();
    assert!(said.contains("add these to your icons.svg: x\n") && !p.has("app/ui/theme/icons.svg"), "{said}");
}
#[test]
fn a_project_replaces_one_component_whole_and_keeps_the_rest() {
    let (p, c) = (Project::new("own", DIALOG), config(&[&kit(), Path::new("app")]));
    assert!(p.check(&c).unwrap().contains("::backdrop"));
    add(&c, &p.places(), &["dialog".into()]).unwrap();
    assert!(!p.has("app/ui/button") && !p.has("app/ui/theme"));
    fs::remove_file(p.0.join("app/ui/dialog/dialog.css")).unwrap();
    assert!(p.check(&c).unwrap_err().contains("dialog.css"));
    p.write("app/ui/dialog/dialog.css", ".root { padding: var(--space-1); }\n.header { display: flex; }\n.title { margin: 0; }\n.unseen { margin: 0; }\n.footer { margin: 0; }\n");
    let css = p.check(&c).unwrap();
    assert!(css.contains("dialog_root") && !css.contains("::backdrop") && css.contains("button_root"), "{css}");
}
#[test]
fn a_projects_tokens_are_set_over_the_kits() {
    let (p, c) = (Project::new("layer", "<main><h1>{name}</h1></main>"), config(&[&kit(), Path::new("app")]));
    p.write("app/tokens.css", ":root { --radius: 0; }");
    let css = p.check(&c).unwrap();
    assert!(css.rfind("--radius:0").unwrap() > css.find("--radius:.5rem").unwrap(), "{css}");
}
