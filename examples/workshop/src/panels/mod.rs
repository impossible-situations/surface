pub mod alerts;
pub mod estimate;
pub mod files;
pub mod look_again;
pub mod notes;
pub mod past;
pub mod print;
pub mod profile;

pub const ALL: [fn() -> crate::registry::Entry; 8] =
    [alerts::entry, estimate::entry, notes::entry, past::entry, profile::entry, look_again::entry, print::entry, files::entry];
