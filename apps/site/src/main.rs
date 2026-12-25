mod bar;
mod home;
mod kit;
mod tour;
mod words;

use surface::Sites;

#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    Sites::new(env!("CARGO_MANIFEST_DIR"))
        .add("bar", bar::app())
        .add("home", home::app())
        .add("kit", kit::app())
        .add("workshop", workshop::app())
        .add("pressure", pressure::app())
        .chrome(bar::frame)
        .run(4400);
}
