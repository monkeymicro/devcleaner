//! Uninstall residue ("orphan") detection.
//!
//! Strategy (AGENTS.md phase 3): collect the installed-software whitelist
//! first, then scan user config / program-data roots for top-level folders
//! whose normalized name is not matched by any installed app, that have no
//! running process pointing into them, and that have not been written to for
//! `min_age_days` (default 30). Everything is only *flagged* as suspected.

use crate::event::EventQueue;
use crate::platform;
use crate::task::{CleanCategory, CleanerTask, EventSink, ScanRequest};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Lowercase alphanumeric-only compact form used for fuzzy name matching.
pub fn compact(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Tokenized form (lowercase words split on non-alphanumeric characters).
pub fn tokens(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

/// True when `folder_name` looks covered by any installed application name.
pub fn matches_installed(folder_name: &str, installed: &[String]) -> bool {
    let folder_compact = compact(folder_name);
    if folder_compact.len() < 2 {
        return true;
    }
    let folder_tokens = tokens(folder_name);
    for app in installed {
        let app_compact = compact(app);
        if app_compact == folder_compact {
            return true;
        }
        // Compact substring match (e.g. folder "myapp" vs "My App 2024").
        if folder_compact.len() >= 4 && (app_compact.contains(&folder_compact) || folder_compact.contains(&app_compact) && app_compact.len() >= 4) {
            return true;
        }
        // Token match (e.g. folder "JetBrains" vs "JetBrains PyCharm 2024.1").
        let app_tokens = tokens(app);
        if folder_tokens.iter().any(|ft| ft.len() >= 3 && app_tokens.iter().any(|at| at == ft || at.starts_with(ft) || ft.starts_with(at) && at.len() >= 4)) {
            return true;
        }
    }
    false
}

struct DirInfo {
    bytes: u64,
    files: u64,
    last_modified: u64, // unix seconds
}

/// Recursively measures a directory and finds the newest write time.
fn inspect_dir(dir: &Path, cancel: &AtomicBool) -> DirInfo {
    let mut info = DirInfo { bytes: 0, files: 0, last_modified: 0 };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = fs::read_dir(&current) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if platform::is_link_like(&path) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    if let Ok(d) = modified.duration_since(UNIX_EPOCH) {
                        info.last_modified = info.last_modified.max(d.as_secs());
                    }
                }
                if meta.is_dir() {
                    stack.push(path);
                } else if meta.is_file() {
                    info.files += 1;
                    info.bytes += meta.len();
                }
            }
        }
    }
    info
}

fn snapshot_running_processes() -> (Vec<String>, HashSet<String>) {
    // Returns (lowercase exe paths, lowercase process names).
    let mut exe_paths = Vec::new();
    let mut names = HashSet::new();
    let mut sys = sysinfo::System::new_all();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    for process in sys.processes().values() {
        names.insert(process.name().to_string_lossy().to_lowercase());
        if let Some(exe) = process.exe() {
            let p = exe.to_string_lossy().replace('/', "\\").to_lowercase();
            if !p.is_empty() {
                exe_paths.push(p);
            }
        }
    }
    (exe_paths, names)
}

fn is_running_in(folder_name: &str, folder_path: &str, exe_paths: &[String], process_names: &HashSet<String>) -> bool {
    let lower_path = folder_path.replace('/', "\\").to_lowercase();
    let folder_compact = compact(folder_name);
    if let Some(exe) = exe_paths.iter().find(|p| p.starts_with(&lower_path)) {
        let _ = exe;
        return true;
    }
    process_names.iter().any(|n| {
        let c = compact(n);
        c == folder_compact || (folder_compact.len() >= 4 && c.contains(&folder_compact))
    })
}

fn run_scan(queue: Arc<EventQueue>, cancel: &AtomicBool, options: &Value) {
    let started = Instant::now();
    let min_age_days = options.get("min_age_days").and_then(|v| v.as_u64()).unwrap_or(30);
    let roots: Vec<String> = options
        .get("roots")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect())
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(platform::orphan_roots);

    queue.emit(json!({"type": "progress", "current": "采集已安装软件白名单…", "done": 0, "total": 0}).to_string());
    let installed = platform::collect_installed_apps();
    if cancel.load(Ordering::Relaxed) {
        queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
        return;
    }
    let (exe_paths, process_names) = snapshot_running_processes();
    let skip_names = platform::orphan_skip_names();

    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut items: Vec<Value> = Vec::new();
    let mut total_bytes = 0u64;
    let mut candidates = 0u64;

    // Collect top-level folders first so progress can report a total.
    let mut folders: Vec<(String, std::path::PathBuf)> = Vec::new();
    for root in &roots {
        if platform::is_protected_path(root) {
            continue;
        }
        let Ok(rd) = fs::read_dir(root) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if platform::is_link_like(&path) {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            folders.push((name, path));
        }
    }

    for (index, (name, path)) in folders.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
            return;
        }
        queue.emit(
            json!({"type": "progress", "current": path.to_string_lossy(), "done": index, "total": folders.len()})
                .to_string(),
        );
        let lower = name.to_lowercase();
        if skip_names.iter().any(|s| *s == lower) {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        if platform::is_protected_path(&path_str) {
            continue;
        }
        candidates += 1;
        if matches_installed(name, &installed) {
            continue;
        }
        if is_running_in(name, &path_str, &exe_paths, &process_names) {
            continue;
        }
        let info = inspect_dir(path, cancel);
        let age_days = now.saturating_sub(info.last_modified) / 86_400;
        if info.last_modified > 0 && age_days < min_age_days {
            continue;
        }
        total_bytes += info.bytes;
        items.push(json!({
            "name": name,
            "path": path_str,
            "root": path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            "bytes": info.bytes,
            "files": info.files,
            "last_modified_ms": info.last_modified * 1000,
            "age_days": age_days,
        }));
    }

    items.sort_by(|a, b| b["bytes"].as_u64().cmp(&a["bytes"].as_u64()));
    queue.emit(
        json!({
            "type": "done",
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "items": items,
            "total_bytes": total_bytes,
            "installed_count": installed.len(),
            "candidates": candidates,
            "roots": roots,
            "min_age_days": min_age_days,
        })
        .to_string(),
    );
}

pub struct OrphanTask {
    queue: Arc<EventQueue>,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for OrphanTask {
    fn default() -> Self {
        Self::new()
    }
}

impl OrphanTask {
    pub fn new() -> Self {
        Self {
            queue: Arc::new(EventQueue::new()),
            running: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        }
    }

    pub fn start_scan(&self, request: ScanRequest, sink: Option<EventSink>) -> bool {
        if self.running.swap(true, Ordering::SeqCst) {
            return false;
        }
        self.queue.reset(sink);
        self.cancel.store(false, Ordering::SeqCst);
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
        let queue = Arc::clone(&self.queue);
        let running = Arc::clone(&self.running);
        let cancel = Arc::clone(&self.cancel);
        let options = request.options.clone();
        let handle = std::thread::spawn(move || {
            run_scan(queue.clone(), &cancel, &options);
            running.store(false, Ordering::SeqCst);
            queue.notify();
        });
        *self.worker.lock().unwrap() = Some(handle);
        true
    }

    pub fn cancel_scan(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.queue.notify();
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

impl Drop for OrphanTask {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        // Detach instead of joining: Drop may run on the UI thread when an engine
        // handle is destroyed; workers observe cancel and exit on their own.
        let handle = self.worker.lock().unwrap().take();
        drop(handle);
    }
}

impl CleanerTask for OrphanTask {
    fn id(&self) -> &'static str {
        "orphans"
    }
    fn display_name(&self) -> &'static str {
        "卸载残留"
    }
    fn category(&self) -> CleanCategory {
        CleanCategory::Orphan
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
    fn whitelist_matching_is_tolerant_but_conservative() {
        let installed = vec![
            "Visual Studio Code".to_string(),
            "JetBrains PyCharm 2024.1".to_string(),
            "Google Chrome".to_string(),
        ];
        assert!(matches_installed("Code", &installed));
        assert!(matches_installed("JetBrains", &installed));
        assert!(matches_installed("google-chrome", &installed));
        assert!(matches_installed("Google", &installed));
        assert!(!matches_installed("LegacyToolXYZ", &installed));
        assert!(!matches_installed("FooBar", &installed));
    }
}
