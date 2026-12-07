//! Verified numerical operations. Domain types and policies live in the callers.
#![forbid(unsafe_code)]

pub mod endpoints;
pub mod index;
pub mod neighbor;
pub mod raster_edge;
pub mod supply;

#[cfg(verus_keep_ghost)]
mod proofs;
