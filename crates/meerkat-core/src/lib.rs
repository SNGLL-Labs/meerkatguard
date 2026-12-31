//! MeerkatGuard core engine.
//!
//! All backend logic lives here, with no Tauri dependency, so it is testable
//! headlessly and shared by the desktop app and the `meerkat-mcp` binary.

pub mod ai;
pub mod browser;
pub mod certify;
pub mod db;
pub mod docker;
pub mod error;
pub mod github;
pub mod load;
pub mod projects;
pub mod repair;
pub mod scanner;
pub mod security;
pub mod skills;
pub mod system;

pub use error::{MeerkatError, Result};
