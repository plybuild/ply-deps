//! The canonical JSON writer. The document types are built on it. The module
//! serialises to bytes in memory and does no IO.

mod writer;

pub use writer::{Display, NotCanonical, Writer, compare, compare_nullable};

mod graph;
mod measure;
mod shared;
pub use graph::Graph;
pub use measure::{Excluded, Files, Measure, Unmeasured};
