//! Skills loader entry point. Implementation lives in `skills_loader`
//! (deliverable name from the 30-skill catalog spec); this module re-exports
//! it so existing `crate::skills::*` paths keep working.

pub mod skills_loader;
pub use skills_loader::*;
