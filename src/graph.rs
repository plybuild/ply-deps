//! Package graph construction from source facts, without IO. Shared names are
//! resolved per reference; only production edges contribute to graph measures.
mod binding;
mod build;
mod cycles;
mod evidence;
mod measures;
mod model;
mod split;
mod status;
mod targets;

pub use build::{build, name_readers};
pub use model::*;

#[cfg(test)]
mod tests;
