pub mod examples;

use surface::Library;

/// Components and their theme.
pub const KIT: Library = Library { name: "kit", at: concat!(env!("CARGO_MANIFEST_DIR"), "/kit") };
/// Page frames, tables, filters and other pieces made of the kit.
pub const BLOCKS: Library = Library { name: "blocks", at: concat!(env!("CARGO_MANIFEST_DIR"), "/blocks") };
