//! Shared contract for every cleanup module (dev cache, installer, duplicate,
//! orphan, toolchain, system cache). The Flutter layer drives all modules
//! through this interface.

use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

/// Event callback used to stream NDJSON lines to the UI (and CLI tests).
pub type EventSink = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanCategory {
    DevCache,
    Installer,
    Duplicate,
    Orphan,
    Toolchain,
    SystemCache,
    DirectoryScan,
    Trash,
}

#[derive(Debug, Clone)]
pub struct ScanRequest {
    /// UTF-8 path (used by the directory scanner; other modules may ignore it).
    pub root: String,
    /// 0 = auto (hardware concurrency, capped at 8).
    pub workers: usize,
    /// Safety bound for tree serialization.
    pub max_depth: usize,
    /// Module specific options (rules_dir, dirs, min_age_days, paths, ...).
    pub options: Value,
}

impl Default for ScanRequest {
    fn default() -> Self {
        Self { root: String::new(), workers: 0, max_depth: 32, options: Value::Null }
    }
}

pub trait CleanerTask: Send + Sync {
    /// Stable identifier used by the UI / FFI dispatch.
    fn id(&self) -> &'static str;
    /// Human readable name shown in the UI.
    fn display_name(&self) -> &'static str;
    fn category(&self) -> CleanCategory;

    /// Starts an asynchronous task. Returns false when a task is already active.
    fn start(&self, request: ScanRequest, sink: Option<EventSink>) -> bool;
    fn cancel(&self);
    fn running(&self) -> bool;

    /// Non-blocking drain of pending NDJSON lines ("" when idle).
    fn poll(&self) -> String;
    /// Blocks up to `timeout_ms` for events, then drains pending lines.
    fn poll_wait(&self, timeout_ms: u64) -> String;
    /// Blocks until the task finished and returns every remaining event line.
    fn drain(&self) -> String;
}
