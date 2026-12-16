//! Multi-version toolchains & driver detection.
//!
//! Versions are aggregated per series (same driver INF / same toolchain). Only
//! strictly older versions of a series that has a newer version are flagged as
//! "recommended to remove", and every entry exposes its size plus either an
//! uninstall command or a guide entry. Nothing is ever deleted silently.

use crate::event::EventQueue;
use crate::platform;
use crate::task::{CleanCategory, CleanerTask, EventSink, ScanRequest};
use serde_json::json;
use std::cmp::Ordering;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct VersionEntry {
    pub version: String,
    pub path: String,
    pub bytes: u64,
    /// driver_delete | command | guide
    pub action_kind: String,
    pub command: Vec<String>,
    pub guide: String,
    pub detail: String,
    /// Existing local file or directory that the UI can open directly
    /// (empty when no such path exists on disk).
    pub open_path: String,
}

#[derive(Debug, Clone)]
pub struct ToolchainGroup {
    pub toolchain: String,
    /// driver | toolchain
    pub kind: String,
    pub versions: Vec<VersionEntry>,
}

/// Numeric version key: extracts all digit groups ("10/12/2023 31.0.15.3699"
/// -> [10, 12, 2023, 31, 0, 15, 3699]).
pub fn version_key(version: &str) -> Vec<u64> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for ch in version.chars() {
        if ch.is_ascii_digit() {
            current.push(ch);
        } else if !current.is_empty() {
            parts.push(current.parse::<u64>().unwrap_or(0));
            current.clear();
        }
    }
    if !current.is_empty() {
        parts.push(current.parse::<u64>().unwrap_or(0));
    }
    parts
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let ka = version_key(a);
    let kb = version_key(b);
    // Compare trailing version components when a date prefix is present.
    let (ta, tb) = if ka.len() > 4 && kb.len() > 4 { (&ka[ka.len() - 4..], &kb[kb.len() - 4..]) } else { (&ka[..], &kb[..]) };
    for (x, y) in ta.iter().zip(tb.iter()) {
        match x.cmp(y) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    ta.len().cmp(&tb.len()).then_with(|| a.cmp(b))
}

fn run_scan(queue: Arc<EventQueue>, cancel: &AtomicBool) {
    let started = Instant::now();
    queue.emit(json!({"type": "progress", "current": "正在枚举驱动与编译链…", "done": 0, "total": 0}).to_string());
    let mut groups = platform::collect_toolchain_groups();
    if cancel.load(AtomicOrdering::Relaxed) {
        queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
        return;
    }
    let total = groups.len();
    let mut json_groups = Vec::new();
    let mut total_items = 0u64;
    let mut recommended_count = 0u64;
    let mut recommended_bytes = 0u64;

    for (index, group) in groups.iter_mut().enumerate() {
        if cancel.load(AtomicOrdering::Relaxed) {
            queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
            return;
        }
        queue.emit(
            json!({"type": "progress", "current": group.toolchain, "done": index, "total": total}).to_string(),
        );
        group.versions.sort_by(|a, b| compare_versions(&b.version, &a.version));
        let latest_version = group.versions.first().map(|v| v.version.clone()).unwrap_or_default();
        let mut versions_json = Vec::new();
        for (vi, entry) in group.versions.iter().enumerate() {
            let is_latest = vi == 0;
            let recommended = !is_latest
                && compare_versions(&entry.version, &latest_version) == Ordering::Less;
            total_items += 1;
            if recommended {
                recommended_count += 1;
                recommended_bytes += entry.bytes;
            }
            let command_text = if entry.command.is_empty() {
                String::new()
            } else {
                entry
                    .command
                    .iter()
                    .map(|a| if a.contains(' ') { format!("\"{}\"", a) } else { a.clone() })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            versions_json.push(json!({
                "version": entry.version,
                "path": entry.path,
                "bytes": entry.bytes,
                "latest": is_latest,
                "recommended": recommended,
                "action_kind": entry.action_kind,
                "command": entry.command,
                "command_text": command_text,
                "guide": entry.guide,
                "detail": entry.detail,
                "open_path": entry.open_path,
            }));
        }
        json_groups.push(json!({
            "toolchain": group.toolchain,
            "kind": group.kind,
            "has_multiple": group.versions.len() > 1,
            "versions": versions_json,
        }));
    }

    queue.emit(
        json!({
            "type": "done",
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "groups": json_groups,
            "total_items": total_items,
            "recommended_count": recommended_count,
            "recommended_bytes": recommended_bytes,
        })
        .to_string(),
    );
}

pub struct ToolchainTask {
    queue: Arc<EventQueue>,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for ToolchainTask {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolchainTask {
    pub fn new() -> Self {
        Self {
            queue: Arc::new(EventQueue::new()),
            running: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        }
    }

    pub fn start_scan(&self, request: ScanRequest, sink: Option<EventSink>) -> bool {
        if self.running.swap(true, AtomicOrdering::SeqCst) {
            return false;
        }
        self.queue.reset(sink);
        self.cancel.store(false, AtomicOrdering::SeqCst);
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
        let queue = Arc::clone(&self.queue);
        let running = Arc::clone(&self.running);
        let cancel = Arc::clone(&self.cancel);
        let _ = request;
        let handle = std::thread::spawn(move || {
            run_scan(queue.clone(), &cancel);
            running.store(false, AtomicOrdering::SeqCst);
            queue.notify();
        });
        *self.worker.lock().unwrap() = Some(handle);
        true
    }

    pub fn cancel_scan(&self) {
        self.cancel.store(true, AtomicOrdering::SeqCst);
        self.queue.notify();
    }

    pub fn is_running(&self) -> bool {
        self.running.load(AtomicOrdering::SeqCst)
    }
}

impl Drop for ToolchainTask {
    fn drop(&mut self) {
        self.cancel.store(true, AtomicOrdering::SeqCst);
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
    }
}

impl CleanerTask for ToolchainTask {
    fn id(&self) -> &'static str {
        "toolchains"
    }
    fn display_name(&self) -> &'static str {
        "编译链与驱动"
    }
    fn category(&self) -> CleanCategory {
        CleanCategory::Toolchain
    }
    fn start(&self, request: ScanRequest, sink: Option<EventSink>) -> bool {
        self.start_scan(request, sink)
    }
    fn cancel(&self) {
        self.cancel_scan();
    }
    fn running(&self) -> bool {
        self.is_running()
    }
    fn poll(&self) -> String {
        self.queue.poll()
    }
    fn poll_wait(&self, timeout_ms: u64) -> String {
        self.queue.poll_wait(timeout_ms, &self.running)
    }
    fn drain(&self) -> String {
        self.queue.drain(&self.running)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_handles_dates_and_dotted_versions() {
        assert_eq!(compare_versions("07/25/2013 6.60.0.0", "01/02/2024 31.0.15.3699"), Ordering::Less);
        assert_eq!(compare_versions("14.44.35207", "14.51.36231"), Ordering::Less);
        assert_eq!(compare_versions("1.100.1", "1.100.1"), Ordering::Equal);
        assert_eq!(compare_versions("1.9.0", "1.10.0"), Ordering::Less);
        assert_eq!(compare_versions("12.4.1", "12.4.0"), Ordering::Greater);
        assert_eq!(version_key("10/12/2023 31.0.15.3699"), vec![10, 12, 2023, 31, 0, 15, 3699]);
    }
}
