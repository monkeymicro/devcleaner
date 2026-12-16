//! Developer package cache module driven by external `rules/*.json`.

use crate::event::EventQueue;
use crate::exec::run_capture;
use crate::rules::{expand_path, load_rules};
use crate::task::{CleanCategory, CleanerTask, EventSink, ScanRequest};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// Recursively sums file count and bytes under `dir`, skipping links and
/// protected system directories. Returns (files, bytes).
pub fn measure_dir(dir: &Path, cancel: &AtomicBool) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack: Vec<PathBuf> = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = fs::read_dir(&current) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if crate::platform::is_link_like(&path) {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if crate::platform::is_protected_path(&path.to_string_lossy()) {
                    continue;
                }
                stack.push(path);
            } else if ft.is_file() {
                if let Ok(meta) = entry.metadata() {
                    files += 1;
                    bytes += meta.len();
                }
            }
        }
    }
    (files, bytes)
}

pub struct DevCacheTask {
    queue: Arc<EventQueue>,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for DevCacheTask {
    fn default() -> Self {
        Self::new()
    }
}

impl DevCacheTask {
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

        let rules_dir = request
            .options
            .get("rules_dir")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("rules"));

        let queue = Arc::clone(&self.queue);
        let running = Arc::clone(&self.running);
        let cancel = Arc::clone(&self.cancel);
        let handle = std::thread::spawn(move || {
            run_scan(queue.clone(), &cancel, &rules_dir);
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

impl Drop for DevCacheTask {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        // Detach instead of joining: Drop may run on the UI thread when an engine
        // handle is destroyed; workers observe cancel and exit on their own.
        let handle = self.worker.lock().unwrap().take();
        drop(handle);
    }
}

impl CleanerTask for DevCacheTask {
    fn id(&self) -> &'static str {
        "dev_cache"
    }
    fn display_name(&self) -> &'static str {
        "开发包缓存"
    }
    fn category(&self) -> CleanCategory {
        CleanCategory::DevCache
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

/// Resolves the cache path of a rule: prefer the tool's own query command,
/// fall back to expanded default paths.
fn resolve_cache_path(rule: &crate::rules::Rule) -> (Option<PathBuf>, &'static str) {
    if let Some(query) = &rule.query {
        if let Ok(stdout) = run_capture(&query.command, 4000) {
            if let Some(line) = stdout.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).last() {
                let p = PathBuf::from(line);
                if p.exists() {
                    return (Some(p), "command");
                }
            }
        }
    }
    for template in rule.platform_paths() {
        let p = expand_path(&template);
        if p.exists() {
            return (Some(p), "fallback");
        }
    }
    (None, "missing")
}

fn run_scan(queue: Arc<EventQueue>, cancel: &AtomicBool, rules_dir: &Path) {
    let started = Instant::now();
    let rules = match load_rules(rules_dir) {
        Ok(r) => r,
        Err(msg) => {
            queue.emit(json!({"type": "error", "message": msg}).to_string());
            return;
        }
    };
    let total = rules.len();
    let mut items = Vec::new();
    let mut total_bytes = 0u64;

    for (index, rule) in rules.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            queue.emit(
                json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64, "done": index, "total": total})
                    .to_string(),
            );
            return;
        }
        queue.emit(
            json!({"type": "progress", "current": rule.name, "done": index, "total": total, "bytes": total_bytes})
                .to_string(),
        );

        let (path, source) = resolve_cache_path(rule);
        if let Some(path) = path {
            if !crate::platform::is_protected_path(&path.to_string_lossy()) {
                let (files, bytes) = measure_dir(&path, cancel);
                total_bytes += bytes;
                let clean_command = rule.clean.as_ref().map(|c| c.command.clone());
                items.push(json!({
                    "id": rule.id,
                    "name": rule.name,
                    "description": rule.description,
                    "note": rule.note,
                    "path": path.to_string_lossy(),
                    "exists": true,
                    "files": files,
                    "bytes": bytes,
                    "source": source,
                    "clean_command": clean_command,
                    "can_trash": !crate::platform::is_protected_path(&path.to_string_lossy()),
                }));
                continue;
            }
        }
        items.push(json!({
            "id": rule.id,
            "name": rule.name,
            "description": rule.description,
            "note": rule.note,
            "path": null,
            "exists": false,
            "files": 0,
            "bytes": 0,
            "source": "missing",
            "clean_command": rule.clean.as_ref().map(|c| c.command.clone()),
        }));
    }

    if cancel.load(Ordering::Relaxed) {
        queue.emit(
            json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64, "done": total, "total": total})
                .to_string(),
        );
        return;
    }
    queue.emit(
        json!({"type": "progress", "current": "", "done": total, "total": total, "bytes": total_bytes}).to_string(),
    );
    queue.emit(
        json!({
            "type": "done",
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "items": items,
            "total_bytes": total_bytes,
        })
        .to_string(),
    );
}
