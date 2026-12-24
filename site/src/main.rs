mod bar;
mod home;
mod tour;

use surface::Sites;

fn main() {
    Sites::new(env!("CARGO_MANIFEST_DIR"))
        .add("bar", bar::app())
        .add("home", home::app())
        .add("workshop", workshop::app())
        .add("pressure", pressure::app())
        .add("workbench", workbench::app())
        .frame(bar::frame)
        .run(4400);
}
