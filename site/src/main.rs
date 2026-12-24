macro_rules! model { ($($i:item)*) => { $( #[derive(surface::Model, serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)] #[serde(default)] $i )* } }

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
        .frame(bar::frame)
        .run(4400);
}
