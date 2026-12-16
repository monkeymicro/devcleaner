//! Old installer / archive cleanup module.
//!
//! Scans Downloads / Desktop (configurable) for installer artifacts, verifies
//! the file magic matches the extension, and keeps files older than
//! `min_age_days` (default 30).

use crate::event::EventQueue;
use crate::platform;
use crate::task::{CleanCategory, CleanerTask, EventSink, ScanRequest};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn lowercase_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn kind_for_name(name: &str) -> Option<&'static str> {
    if name.ends_with(".exe") {
        Some("exe")
    } else if name.ends_with(".msi") || name.ends_with(".msix") {
        Some("msi")
    } else if name.ends_with(".deb") {
        Some("deb")
    } else if name.ends_with(".rpm") {
        Some("rpm")
    } else if name.ends_with(".appimage") {
        Some("appimage")
    } else if name.ends_with(".dmg") {
        Some("dmg")
    } else if name.ends_with(".pkg") {
        Some("pkg")
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some("tgz")
    } else if name.ends_with(".tar.xz") {
        Some("txz")
    } else if name.ends_with(".zip") {
        Some("zip")
    } else if name.ends_with(".iso") {
        Some("iso")
    } else {
        None
    }
}

/// Checks the first bytes of a file against the expected magic for `kind`.
pub fn magic_matches(path: &Path, kind: &str) -> bool {
    let Ok(mut file) = File::open(path) else { return false };
    let mut head = [0u8; 8];
    let read = file.read(&mut head).unwrap_or(0);
    let starts = |sig: &[u8]| read >= sig.len() && &head[..sig.len()] == sig;
    match kind {
        "exe" | "msi" => starts(b"MZ"),
        "deb" => starts(b"!<arch>\n"),
        "rpm" => starts(&[0xED, 0xAB, 0xEE, 0xDB]),
        "appimage" => starts(&[0x7F, b'E', b'L', b'F']),
        "tgz" => starts(&[0x1F, 0x8B]),
        "txz" => starts(&[0xFD, b'7', b'z', b'X', b'Z', 0x00]),
        "zip" | "msix" => starts(b"PK\x03\x04") || starts(b"PK\x05\x06"),
        "iso" => {
            if file.seek(SeekFrom::Start(0x8001)).is_err() {
                return false;
            }
            let mut sig = [0u8; 5];
            file.read_exact(&mut sig).is_ok() && &sig == b"CD001"
        }
        // dmg trailer is at the end of the file; pkg is an xar archive ("xar!").
        "dmg" => {
            let Ok(meta) = file.metadata() else { return false };
            if meta.len() < 512 {
                return false;
            }
            if file.seek(SeekFrom::Start(meta.len() - 512)).is_err() {
                return false;
            }
            let mut tail = [0u8; 4];
            file.read_exact(&mut tail).is_ok() && &tail == b"koly"
        }
        "pkg" => starts(b"xar!"),
        _ => false,
    }
}

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn collect_from_dir(
    dir: &Path,
    cancel: &AtomicBool,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<(PathBuf, fs::Metadata, &'static str)>,
    counter: &mut u64,
) {
    if !dir.is_dir() {
        return;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(rd) = fs::read_dir(&current) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            if platform::is_link_like(&path) {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if platform::is_protected_path(&path.to_string_lossy()) || platform::is_scan_skip_dir(&path) {
                    continue;
                }
                stack.push(path);
            } else if ft.is_file() {
                *counter += 1;
                let name = lowercase_name(&path);
                let Some(kind) = kind_for_name(&name) else { continue };
                let key = path.to_string_lossy().to_string();
                if !seen.insert(key) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                if magic_matches(&path, kind) {
                    out.push((path, meta, kind));
                }
            }
        }
    }
}

fn run_scan(queue: Arc<EventQueue>, cancel: &AtomicBool, options: &Value) {
    let started = Instant::now();
    let min_age_days = options.get("min_age_days").and_then(|v| v.as_u64()).unwrap_or(30);
    let dirs: Vec<PathBuf> = options
        .get("dirs")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(PathBuf::from).collect())
        .filter(|v: &Vec<PathBuf>| !v.is_empty())
        .unwrap_or_else(|| platform::default_installer_dirs().into_iter().map(PathBuf::from).collect());

    let mut candidates = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut scanned_files = 0u64;
    let mut scanned_dirs = Vec::new();

    for dir in &dirs {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !dir.exists() {
            continue;
        }
        let dir_str = dir.to_string_lossy().to_string();
        if platform::is_protected_path(&dir_str) {
            continue;
        }
        scanned_dirs.push(dir_str.clone());
        queue.emit(json!({"type": "progress", "current": dir_str, "scanned": scanned_files, "found": candidates.len()}).to_string());
        collect_from_dir(dir, cancel, &mut seen, &mut candidates, &mut scanned_files);
    }

    if cancel.load(Ordering::Relaxed) {
        queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
        return;
    }

    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut items = Vec::new();
    let mut total_bytes = 0u64;
    for (path, meta, kind) in candidates {
        let modified_secs = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let age_days = now.saturating_sub(modified_secs) / 86_400;
        if age_days < min_age_days {
            continue;
        }
        let size = meta.len();
        total_bytes += size;
        items.push(json!({
            "name": path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            "path": path.to_string_lossy(),
            "size": size,
            "modified_ms": mtime_ms(&meta),
            "age_days": age_days,
            "kind": kind,
        }));
    }
    items.sort_by(|a, b| b["size"].as_u64().cmp(&a["size"].as_u64()));
    let count = items.len();
    queue.emit(
        json!({
            "type": "done",
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "items": items,
            "count": count,
            "total_bytes": total_bytes,
            "scanned_files": scanned_files,
            "scanned_dirs": scanned_dirs,
            "min_age_days": min_age_days,
        })
        .to_string(),
    );
}

pub struct InstallerTask {
    queue: Arc<EventQueue>,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for InstallerTask {
    fn default() -> Self {
        Self::new()
    }
}

impl InstallerTask {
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

impl Drop for InstallerTask {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        // Detach instead of joining: Drop may run on the UI thread when an engine
        // handle is destroyed; workers observe cancel and exit on their own.
        let handle = self.worker.lock().unwrap().take();
        drop(handle);
    }
}

impl CleanerTask for InstallerTask {
    fn id(&self) -> &'static str {
        "installers"
    }
    fn display_name(&self) -> &'static str {
        "历史安装包"
    }
    fn category(&self) -> CleanCategory {
        CleanCategory::Installer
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
    use std::io::Write;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("devcleaner_inst_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn magic_detection_matches_real_headers() {
        let dir = temp_dir("magic");
        let exe = dir.join("setup.exe");
        let mut f = File::create(&exe).unwrap();
        f.write_all(b"MZ\x90\x00rest").unwrap();
        drop(f);
        assert!(magic_matches(&exe, "exe"));

        let fake = dir.join("fake.exe");
        let mut f = File::create(&fake).unwrap();
        f.write_all(b"not an executable").unwrap();
        drop(f);
        assert!(!magic_matches(&fake, "exe"));

        let tgz = dir.join("a.tar.gz");
        let mut f = File::create(&tgz).unwrap();
        f.write_all(&[0x1F, 0x8B, 0x08, 0x00]).unwrap();
        drop(f);
        assert!(magic_matches(&tgz, "tgz"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_filters_by_age_and_magic() {
        let dir = temp_dir("scan");
        // Old valid exe (mtime forced to 40 days ago).
        let old_exe = dir.join("old-setup.exe");
        let mut f = File::create(&old_exe).unwrap();
        f.write_all(b"MZ old installer bytes").unwrap();
        drop(f);
        let old_time = SystemTime::now() - std::time::Duration::from_secs(40 * 86_400);
        let _ = filetime_set(&old_exe, old_time);
        // Old but fake magic.
        let old_fake = dir.join("old-fake.msi");
        fs::write(&old_fake, b"plain text").unwrap();
        let _ = filetime_set(&old_fake, old_time);
        // Fresh valid exe.
        let fresh = dir.join("fresh.exe");
        fs::write(&fresh, b"MZ fresh").unwrap();

        let task = InstallerTask::new();
        let options = json!({"dirs": [dir.to_string_lossy()], "min_age_days": 30});
        assert!(task.start_scan(ScanRequest { options, ..Default::default() }, None));
        let events: Vec<Value> = task.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let done = events.iter().find(|e| e["type"] == "done").expect("done");
        let items = done["items"].as_array().unwrap();
        assert_eq!(items.len(), 1, "items={:?}", items);
        assert_eq!(items[0]["name"], "old-setup.exe");
        assert_eq!(items[0]["kind"], "exe");
        let _ = fs::remove_dir_all(&dir);
    }

    fn filetime_set(path: &Path, time: SystemTime) -> std::io::Result<()> {
        // Setting mtime without extra crates: use `std::fs::File::set_modified` (Rust 1.75+).
        let f = File::options().write(true).open(path)?;
        f.set_modified(time)
    }
}
