use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    thread::sleep,
    time::{Duration, SystemTime},
};

const FROM: &str = env!("CARGO_PKG_REPOSITORY");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNSTAMPED: &str = "0.0.0";
const AGAIN: i32 = 75;
const SKILL: &str = include_str!("../skills/surface/SKILL.md");
const KIT: &str = include_str!("../skills/surface-kit/SKILL.md");
const FILES: [(&str, &str); 13] = [
    ("Cargo.toml", include_str!("../template/manifest.toml")),
    (".gitignore", include_str!("../template/ignore")),
    ("CLAUDE.md", include_str!("../template/CLAUDE.md")),
    ("README.md", include_str!("../template/README.md")),
    ("surface.json", include_str!("../template/surface.json")),
    ("tsconfig.json", include_str!("../template/tsconfig.json")),
    ("src/main.rs", include_str!("../template/src/main.rs")),
    ("src/models.rs", include_str!("../template/src/models.rs")),
    ("app/theme/tokens.css", include_str!("../template/app/theme/tokens.css")),
    ("app/pages/shelf/shelf.view.html", include_str!("../template/app/pages/shelf/shelf.view.html")),
    ("app/pages/shelf/shelf.css", include_str!("../template/app/pages/shelf/shelf.css")),
    ("app/pages/book/book.view.html", include_str!("../template/app/pages/book/book.view.html")),
    ("app/pages/book/book.css", include_str!("../template/app/pages/book/book.css")),
];

const HELP: &str = "Starts, runs and checks a Surface app

  cargo surface new <name>       writes a new app in a folder of that name
      --path <checkout>          and has it use the framework from a folder on this machine
  cargo surface dev              runs the app, and compiles it again when its Rust changes
  cargo surface check            reads every view and names what is wrong
  cargo surface build            makes a release
  cargo surface publish          uploads the last release to the store
  cargo surface serve            runs the last release
  cargo surface draw             draws views from JSON lines on stdin
  cargo surface parts | styles   lists the components, or the classes
  cargo surface parts <name>     says when to use a component, what it takes, and shows an example
  cargo surface add <component>  copies one of the kit's components into the app
  cargo surface theme <dir> <p>  checks a theme for page <p> (or `themes` for a folder of themes)
  cargo surface skill [folder]   writes two skills for coding agents, in .claude/skills unless told
  cargo surface version          says which version of the command this is

  -p <package>                   names the app, in a workspace that has several

Any other command goes to the app's own program.";

fn take_package(args: &mut Vec<String>) -> Result<Option<String>, String> {
    let Some(i) = args.iter().position(|a| a == "-p" || a == "--package" || a.starts_with("--package=")) else {
        return Ok(None);
    };
    let flag = args.remove(i);
    if let Some(pkg) = flag.strip_prefix("--package=") {
        if pkg.is_empty() {
            return Err("--package needs a package name".into());
        }
        return Ok(Some(pkg.to_string()));
    }
    if i < args.len() { Ok(Some(args.remove(i))) } else { Err(format!("{flag} needs a package name")) }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "surface") {
        args.remove(0);
    }
    let Some(act) = args.first().cloned() else {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    };
    let done = match act.as_str() {
        "help" | "-h" | "--help" => {
            println!("{HELP}");
            Ok(0)
        }
        "version" | "-V" | "--version" => {
            println!("cargo-surface {VERSION}");
            Ok(0)
        }
        "new" => new(&args[1..]).map(|()| 0),
        "skill" => {
            if args.len() > 2 {
                Err("skill takes at most one folder path".into())
            } else {
                skill(args.get(1).map_or(".claude/skills", String::as_str)).map(|()| 0)
            }
        }
        _ => match take_package(&mut args) {
            Err(e) => Err(e),
            Ok(package) => match args.first().map(String::as_str) {
                Some("dev") => dev(package.as_deref(), &args[1..]),
                Some(_) => cargo(&["run", "-q"], package.as_deref(), &args, false),
                None => {
                    println!("{HELP}");
                    Ok(0)
                }
            },
        },
    };
    match done {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn program() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()))
}
fn cargo(act: &[&str], package: Option<&str>, rest: &[String], open: bool) -> Result<u8, String> {
    let mut c = program();
    c.args(act);
    if let Some(p) = package {
        c.args(["-p", p]);
    }
    if !rest.is_empty() {
        c.arg("--").args(rest);
    }
    if open {
        c.env("OPEN", "1");
    }
    let s = c.status().map_err(|e| format!("cargo did not start: {e}"))?;
    let code = s.code().unwrap_or(1);
    Ok(u8::try_from(code).unwrap_or(1))
}

fn new(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let path = args
        .iter()
        .position(|a| a == "--path")
        .map(|i| {
            args.remove(i);
            if i < args.len() { Ok(args.remove(i)) } else { Err("--path needs the folder that holds the framework") }
        })
        .transpose()?;
    let [name] = args.as_slice() else { return Err("name the app, as in `cargo surface new shelf`".into()) };
    let at = PathBuf::from(name);
    let called = at.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if !called.starts_with(|c: char| c.is_ascii_lowercase())
        || !called.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(format!("`{called}` cannot name a package. Use small letters, numbers and hyphens"));
    }
    if at.exists() {
        return Err(format!("{} is there already", at.display()));
    }
    let from = |krate: &str| match &path {
        Some(p) => std::fs::canonicalize(p).map_err(|e| format!("{p}: {e}")).and_then(|p| {
            let p = p.join("crates").join(krate);
            if p.exists() { Ok(format!("{{ path = {:?} }}", p.display().to_string())) } else { Err(format!("there is no {}", p.display())) }
        }),
        None => Ok(released(VERSION)),
    };
    let (surface, kit) = (from("surface")?, from("surface-kit")?);
    let guide = |skill: &'static str| skill.splitn(3, "---\n").nth(2).unwrap_or(skill).trim_start();
    for (file, text) in FILES.into_iter().chain([("AGENTS.md", guide(SKILL)), ("KIT.md", guide(KIT))]) {
        write(&at.join(file), &text.replace("{{name}}", called).replace("{{surface}}", &surface).replace("{{kit}}", &kit))?
    }
    println!("{name} is ready. Run it with\n\n  cd {name}\n  cargo surface dev");
    Ok(())
}

fn released(version: &str) -> String {
    let tag = if version == UNSTAMPED { String::new() } else { format!(", tag = \"v{version}\"") };
    format!("{{ git = \"{FROM}\"{tag} }}")
}

fn write(to: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(to.parent().unwrap()).and_then(|_| std::fs::write(to, text)).map_err(|e| format!("{}: {e}", to.display()))
}

fn skill(folder: &str) -> Result<(), String> {
    for (name, text) in [("surface", SKILL), ("surface-kit", KIT)] {
        let to = Path::new(folder).join(name).join("SKILL.md");
        write(&to, text)?;
        println!("wrote {}", to.display())
    }
    Ok(())
}

type Times = BTreeMap<PathBuf, SystemTime>;
fn rust(dirs: &[PathBuf]) -> Times {
    fn walk(at: &Path, out: &mut Times) {
        for f in std::fs::read_dir(at).into_iter().flatten().flatten() {
            let p = f.path();
            let name = f.file_name();
            if p.is_dir() {
                if name != "target" && name != "node_modules" && name != "build" && !name.to_string_lossy().starts_with('.') {
                    walk(&p, out)
                }
                continue;
            }
            if (p.extension().is_some_and(|e| e == "rs") || name == "Cargo.toml")
                && let Ok(t) = f.metadata().and_then(|m| m.modified())
            {
                out.insert(p, t);
            }
        }
    }
    let mut out = Times::new();
    for d in dirs {
        walk(d, &mut out)
    }
    out
}
fn mine() -> Vec<PathBuf> {
    let o = program().args(["metadata", "--no-deps", "--format-version", "1"]).stderr(Stdio::null()).output();
    let text = o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let all: Vec<PathBuf> = text
        .split("\"manifest_path\":\"")
        .skip(1)
        .filter_map(|t| Path::new(t.split('"').next()?).parent().map(Path::to_path_buf))
        .collect();
    if all.is_empty() { vec![".".into()] } else { all }
}

fn dev(package: Option<&str>, rest: &[String]) -> Result<u8, String> {
    let mut open = cfg!(target_os = "macos") && std::env::var_os("OPEN").is_none();
    let act: Vec<String> = std::iter::once("dev".to_string()).chain(rest.iter().cloned()).collect();
    loop {
        let dirs = mine();
        let before = rust(&dirs);
        if cargo(&["build"], package, &[], false)? == 0 {
            let code = cargo(&["run", "-q"], package, &act, open)?;
            if i32::from(code) != AGAIN && rust(&dirs) == before {
                return Ok(code);
            }
            open = false;
        } else {
            println!("waiting for a .rs file to change");
            while rust(&dirs) == before {
                sleep(Duration::from_millis(500))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_app_uses_the_release_its_command_came_from() {
        assert!(released("26.527.60000").contains(r#"tag = "v26.527.60000""#));
        assert!(!released(UNSTAMPED).contains("tag"));
    }
}
