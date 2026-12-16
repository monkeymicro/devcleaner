//! DevCleaner core engine.
//!
//! Layering follows AGENTS.md: `task` defines the module contract, each
//! cleanup module implements it, `engine` dispatches by stable task id,
//! `platform` isolates Windows/Linux specifics and `ffi` exposes the C ABI
//! consumed by Flutter through `dart:ffi`.

pub mod dev_cache;
pub mod duplicates;
pub mod engine;
pub mod event;
pub mod exec;
pub mod ffi;
pub mod helper;
pub mod installer;
pub mod ops;
pub mod oplog;
pub mod orphans;
pub mod platform;
pub mod rules;
pub mod scanner;
pub mod task;
pub mod toolchains;

pub use engine::Engine;
pub use scanner::{DirectoryScanner, TreeNode};
pub use task::{CleanCategory, CleanerTask, EventSink, ScanRequest};

pub fn engine_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn default_scan_root() -> String {
    platform::default_scan_root()
}

pub fn is_protected_path(path: &str) -> bool {
    platform::is_protected_path(path)
}

pub fn is_link_like(path: &std::path::Path) -> bool {
    platform::is_link_like(path)
}
