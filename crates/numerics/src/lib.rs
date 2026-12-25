#![forbid(unsafe_code)]
//! Scientific COMPUTATION primitives, not gameplay rules.
//!
//! ndarray: spatially indexed numeric fields, heightmaps, batching.
//! nalgebra: small-vector geometry / offline transforms.
//! faer (opt-in): dense linear algebra only when an actual workload needs it.
//!
//! No path or supply rules, no GameState, no Bevy, no `petgraph`.
//! Integer fixed-scale quantities remain authoritative for game decisions.
pub mod control_raster;
pub mod distance_field;
#[cfg(feature = "dense-linalg")]
pub mod dense;
pub mod error;
pub mod field;
pub mod geometry;
pub mod legacy_height;
pub mod legacy_hex_geometry;
mod parquet_members;
pub use parquet_members::ParquetMemberError;
pub mod scalar;
pub mod terrain_raster;
pub mod vector_raster;
