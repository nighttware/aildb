//! aildb, a local vector database in one file.
//!
//! The library is what the executable is made of and what a program that
//! names aildb as a dependency calls. Nothing here prints or ends the
//! process: an error is returned, and only `src/main.rs` and `src/cli`
//! turn one into a line and an exit status.

/// The version of aildb, as `aildb --version` prints it after the
/// name: a program that has the library in it says with it which
/// engine it has.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod build;
pub mod embed;
pub mod error;
pub mod format;
pub mod hook;
pub mod index;
pub mod mcp;
pub mod search;
pub mod status;
pub mod store;
pub mod transcribe;
