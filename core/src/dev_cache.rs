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
        let options = request.options.clone();

        let queue = Arc::clone(&self.queue);
        let running = Arc::clone(&self.running);
        let cancel = Arc::clone(&self.cancel);
        let handle = std::thread::spawn(move || {
            run_scan(queue.clone(), &cancel, &rules_dir, &options);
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
/// fall back to expanded default paths. Only paths inside `disk_root` are
/// accepted; otherwise the first existing off-disk path is reported so the UI
/// can show that the cache lives on another disk.
fn resolve_cache_path(
    rule: &crate::rules::Rule,
    disk_root: Option<&str>,
) -> (Option<PathBuf>, &'static str, Option<String>) {
    let mut off_disk: Option<String> = None;
    let mut consider = |p: PathBuf, source: &'static str| -> Option<(Option<PathBuf>, &'static str, Option<String>)> {
        if !p.exists() {
            return None;
        }
        if crate::rules::path_in_scope(&p, disk_root) {
            return Some((Some(p), source, None));
        }
        if off_disk.is_none() {
            off_disk = Some(p.to_string_lossy().to_string());
        }
        None
    };
    if let Some(query) = &rule.query {
        if let Ok(stdout) = run_capture(&query.command, 4000) {
            if let Some(line) = stdout.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).last() {
                if let Some(found) = consider(PathBuf::from(line), "command") {
                    return found;
                }
            }
        }
    }
    for template in rule.platform_paths() {
        if let Some(found) = consider(expand_path(&template), "fallback") {
            return found;
        }
    }
    (None, "missing", off_disk)
}

fn run_scan(queue: Arc<EventQueue>, cancel: &AtomicBool, rules_dir: &Path, options: &serde_json::Value) {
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
    let disk_root = options.get("disk_root").and_then(|v| v.as_str()).map(|s| s.to_string());
    let disk_root_ref = disk_root.as_deref();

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

        let (path, source, off_disk) = resolve_cache_path(rule, disk_root_ref);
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
        if let Some(other_path) = off_disk {
            items.push(json!({
                "id": rule.id,
                "name": rule.name,
                "description": rule.description,
                "note": rule.note,
                "path": other_path,
                "exists": false,
                "files": 0,
                "bytes": 0,
                "source": "other_disk",
                "clean_command": rule.clean.as_ref().map(|c| c.command.clone()),
            }));
            continue;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("devcleaner_devcache_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn disk_root_limits_results_to_selected_disk() {
        let base = temp_dir("scope");
        let disk = base.join("disk_d");
        let other = base.join("disk_c");
        fs::create_dir_all(disk.join("cache_on_d")).unwrap();
        fs::create_dir_all(other.join("cache_on_c")).unwrap();
        fs::write(disk.join("cache_on_d").join("a.bin"), vec![0u8; 64]).unwrap();
        fs::write(other.join("cache_on_c").join("b.bin"), vec![0u8; 128]).unwrap();
        let rules_dir = base.join("rules");
        fs::create_dir_all(&rules_dir).unwrap();
        fs::write(
            rules_dir.join("on_d.json"),
            json!({"id": "on_d", "name": "D cache", "paths": [disk.join("cache_on_d").to_string_lossy()]}).to_string(),
        )
        .unwrap();
        fs::write(
            rules_dir.join("on_c.json"),
            json!({"id": "on_c", "name": "C cache", "paths": [other.join("cache_on_c").to_string_lossy()]}).to_string(),
        )
        .unwrap();

        let task = DevCacheTask::new();
        let options = json!({"rules_dir": rules_dir.to_string_lossy(), "disk_root": disk.to_string_lossy()});
        assert!(task.start_scan(ScanRequest { options, ..Default::default() }, None));
        let events: Vec<serde_json::Value> = task.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let done = events.iter().find(|e| e["type"] == "done").expect("done");
        let items = done["items"].as_array().unwrap();
        let on_d = items.iter().find(|i| i["id"] == "on_d").unwrap();
        let on_c = items.iter().find(|i| i["id"] == "on_c").unwrap();
        assert_eq!(on_d["exists"], true);
        assert_eq!(on_d["bytes"], 64);
        assert_eq!(on_c["exists"], false);
        assert_eq!(on_c["bytes"], 0);
        assert_eq!(on_c["source"], "other_disk");
        assert_eq!(done["total_bytes"], 64);
        let _ = fs::remove_dir_all(&base);
    }
}
