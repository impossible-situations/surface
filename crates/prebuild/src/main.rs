use surface_kit::{BLOCKS, KIT};

fn main() {
    let check = std::env::args().any(|a| a == "--check");
    match surface::scripts::prebuild(&[KIT, BLOCKS], !check) {
        Ok(changed) if check && !changed.is_empty() => {
            for f in changed {
                eprintln!("{} is out of date", f.display())
            }
            eprintln!("run `cargo run -p prebuild`");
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
