//! The model reach-jvm-v1 with exact fractions: the reach R of a graph of
//! weighted packages (R-REACH), the scale from R to the score D (R-SCALE), the
//! status of the result (R-DEP), tolerated omissions (R-OMIT) and the check of
//! the input (R-CHECK). The module knows no graph module: the caller gives
//! nodes and production edges as plain values. It does no IO and uses no
//! floating point.

mod measure;
mod omit;
mod ratio;
mod scale;

pub use measure::{
    Context, Edge, Error, GraphStatus, Input, MAX_CODE_LINES, MINIMUM_CODE_LINES, Measurement,
    Node, REASON_BELOW_MINIMUM_SIZE, REASON_PARTIAL, REASON_UNAVAILABLE, Row, Status, measure,
};
pub use omit::{OmitBasis, Omitted, omit};
pub use ratio::Ratio;
pub use scale::slope;
