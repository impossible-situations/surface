#![deny(unreachable_pub)]

#[cfg(feature = "check")]
mod acts;
#[cfg(feature = "check")]
pub mod css;
#[cfg(feature = "check")]
pub mod elements;
pub mod expr;
mod fault;
mod files;
#[cfg(feature = "check")]
pub mod fold;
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
#[cfg(feature = "check")]
pub mod syntax;
#[cfg(feature = "check")]
pub mod types;

pub use fault::*;
pub use files::*;
pub use model::*;
#[doc(hidden)]
pub use serde_json;

pub const LANGUAGE: u64 = 1;
