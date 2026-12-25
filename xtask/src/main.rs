mod sizes;

use surface_kit::{BLOCKS, KIT};

fn prebuild(check: bool) -> Result<(), String> {
    let changed = surface::scripts::prebuild(&[KIT, BLOCKS], !check)?;
    if check && !changed.is_empty() {
        let stale: String = changed.iter().map(|f| format!("{} is out of date\n", f.display())).collect();
        return Err(stale + "run `cargo xtask prebuild`");
    }
    for f in changed {
        println!("wrote {}", f.display())
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["prebuild"] => prebuild(false),
        ["prebuild", "--check"] => prebuild(true),
        ["sizes"] => sizes::check(),
        _ => {
            eprintln!("usage: cargo xtask prebuild [--check] | sizes");
            std::process::exit(2)
        }
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
