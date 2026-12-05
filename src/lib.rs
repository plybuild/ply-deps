//! ply-deps measures the dependencies between the packages of Java code: how
//! far a change in one package reaches, and which packages form cycles. The
//! result is one JSON document with exact fractions and no floating point.
//!
//! The modules depend in one direction: `main` → `pipeline` → the rest.
//! `facts`, `graph`, `reach`, `explain` and `report` do no IO.

pub mod explain;
pub mod facts;
pub mod graph;
pub mod javafacts;
pub mod pipeline;
pub mod reach;
pub mod report;
pub mod scan;
