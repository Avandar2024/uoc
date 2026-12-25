#![forbid(unsafe_code)]
//! Read-only adapters for a trusted local installation. No ECS or GPU objects.
pub mod catalog;
pub mod campaign;
pub mod colorgrade;
pub mod error;
pub mod lines;
pub mod map;
pub mod model;
pub mod scenery;
pub mod texture;
pub use error::Error;
