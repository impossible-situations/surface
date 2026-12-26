#![deny(unreachable_pub)]

#[cfg(feature = "check")]
mod acts;
#[cfg(feature = "check")]
pub mod css;
mod data;
#[cfg(feature = "check")]
mod elements;
pub mod expr;
mod fault;
mod files;
pub mod form;
#[cfg(feature = "check")]
pub mod html;
pub mod ir;
pub mod kept;
mod model;
#[cfg(feature = "check")]
pub mod parts;
#[cfg(feature = "check")]
pub mod plan;
pub mod reader;
pub mod render;
#[cfg(feature = "check")]
pub mod script;

pub use data::{Data, Datum};
pub use fault::*;
pub use files::*;
pub use model::*;
#[doc(hidden)]
pub use serde_json;

pub const LANGUAGE: u64 = 2;
