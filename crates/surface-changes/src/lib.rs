#![deny(unreachable_pub)]

pub use surface::changes::{Batch, Changes, Cursor, Published, Source, Told};

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(feature = "valkey")]
pub mod valkey;

#[cfg(feature = "postgres")]
pub use postgres::Postgres;
#[cfg(feature = "memory")]
pub use surface::changes::Log as Memory;
#[cfg(feature = "valkey")]
pub use valkey::{Valkey, ValkeyConfig};
