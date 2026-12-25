use surface_kit::{BLOCKS, KIT};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["prebuild"] => false,
        ["prebuild", "--check"] => true,
        _ => {
            eprintln!("usage: cargo xtask prebuild [--check]");
            std::process::exit(2)
        }
    };
    match surface::scripts::prebuild(&[KIT, BLOCKS], !check) {
        Ok(changed) if check && !changed.is_empty() => {
            for f in changed {
                eprintln!("{} is out of date", f.display())
            }
            eprintln!("run `cargo xtask prebuild`");
            std::process::exit(1)
        }
        Ok(changed) => {
            for f in changed {
                println!("wrote {}", f.display())
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }
}
