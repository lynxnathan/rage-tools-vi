//! The pipelines this project's front door runs, as a library: a resource cut out of an archive
//! with the split the parse chose.
//!
//! `rage` is the binary; this is the same work reachable from a viewer, which needs the two
//! segments in memory rather than in two files.

pub mod animreport;
pub mod clips;
pub mod hashscan;
pub mod patchstream;
pub mod pose;
pub mod resource;
pub mod skelscan;
