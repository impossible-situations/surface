#![deny(unreachable_pub)]

#[cfg(feature = "examples")]
pub mod examples;

use surface::Library;

pub const KIT: Library = Library { name: "kit", at: concat!(env!("CARGO_MANIFEST_DIR"), "/kit") };
pub const BLOCKS: Library = Library { name: "blocks", at: concat!(env!("CARGO_MANIFEST_DIR"), "/blocks") };
