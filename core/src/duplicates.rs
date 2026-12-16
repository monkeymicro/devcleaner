//! Cross-directory duplicate finder using the industry "three-level funnel":
//!   1. group by file size
//!   2. partial BLAKE3 over the first + last 4 KB
//!   3. full BLAKE3 over the whole file
//! Hashes are cached in a local SQLite database keyed by
//! (path, size, mtime_ns), so re-scans hit the cache directly.

use crate::event::EventQueue;
use crate::platform;
use crate::task::{CleanCategory, CleanerTask, EventSink, ScanRequest};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Instant, UNIX_EPOCH};

const DEFAULT_EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "png", "jpg", "jpeg", "gif", "bmp", "webp",
];

#[derive(Debug, Clone)]
struct Candidate {
    path: String,
    size: u64,
    mtime_ns: i64,
    mtime_ms: i64,
}

fn partial_hash(path: &Path, size: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    if size <= 8192 {
        let mut buf = Vec::with_capacity(size as usize);
        file.read_to_end(&mut buf)?;
        hasher.update(&buf);
    } else {
        let mut head = [0u8; 4096];
        file.read_exact(&mut head)?;
        hasher.update(&head);
        file.seek(SeekFrom::End(-4096))?;
        let mut tail = [0u8; 4096];
        file.read_exact(&mut tail)?;
        hasher.update(&tail);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn full_hash(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

struct HashCache {
    conn: Connection,
}

impl HashCache {
    fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("无法创建缓存目录：{}", e))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("无法打开哈希缓存数据库：{}", e))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS file_hash (
               path TEXT PRIMARY KEY,
               size INTEGER NOT NULL,
               mtime_ns INTEGER NOT NULL,
               partial_hash TEXT,
               full_hash TEXT
             );",
        )
        .map_err(|e| format!("初始化哈希缓存失败：{}", e))?;
        Ok(Self { conn })
    }

    fn lookup(&self, candidate: &Candidate) -> (Option<String>, Option<String>) {
        self.conn
            .query_row(
                "SELECT size, mtime_ns, partial_hash, full_hash FROM file_hash WHERE path = ?1",
                params![candidate.path],
                |row| {
                    let size: i64 = row.get(0)?;
                    let mtime: i64 = row.get(1)?;
                    let partial: Option<String> = row.get(2)?;
                    let full: Option<String> = row.get(3)?;
                    if size == candidate.size as i64 && mtime == candidate.mtime_ns {
                        Ok((partial, full))
                    } else {
                        Ok((None, None))
                    }
                },
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or((None, None))
    }

    fn store_partial(&self, candidate: &Candidate, hash: &str) {
        let _ = self.conn.execute(
            "INSERT INTO file_hash(path, size, mtime_ns, partial_hash, full_hash)
             VALUES(?1, ?2, ?3, ?4, NULL)
             ON CONFLICT(path) DO UPDATE SET
               size = excluded.size,
               mtime_ns = excluded.mtime_ns,
               partial_hash = excluded.partial_hash,
               full_hash = NULL",
            params![candidate.path, candidate.size as i64, candidate.mtime_ns, hash],
        );
    }

    fn store_full(&self, candidate: &Candidate, hash: &str) {
        let _ = self.conn.execute(
            "INSERT INTO file_hash(path, size, mtime_ns, partial_hash, full_hash)
             VALUES(?1, ?2, ?3, NULL, ?4)
             ON CONFLICT(path) DO UPDATE SET
               size = excluded.size,
               mtime_ns = excluded.mtime_ns,
               full_hash = excluded.full_hash",
            params![candidate.path, candidate.size as i64, candidate.mtime_ns, hash],
        );
    }
}

struct Throttle {
    last: Instant,
}

impl Throttle {
    fn new() -> Self {
        Self { last: Instant::now() }
    }
    fn ready(&mut self) -> bool {
        if self.last.elapsed().as_millis() >= 80 {
            self.last = Instant::now();
            true
        } else {
            false
        }
    }
}

fn collect_candidates(
    dirs: &[PathBuf],
    extensions: &[String],
    min_size: u64,
    queue: &EventQueue,
    cancel: &AtomicBool,
) -> (Vec<Candidate>, u64, u64) {
    let mut out = Vec::new();
    let mut scanned = 0u64;
    let mut skipped_links = 0u64;
    let mut throttle = Throttle::new();
    for dir in dirs {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !dir.is_dir() || platform::is_protected_path(&dir.to_string_lossy()) {
            continue;
        }
        let mut stack = vec![dir.clone()];
        while let Some(current) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let Ok(rd) = fs::read_dir(&current) else { continue };
            for entry in rd.flatten() {
                let path = entry.path();
                if platform::is_link_like(&path) {
                    skipped_links += 1;
                    continue;
                }
                let Ok(ft) = entry.file_type() else { continue };
                if ft.is_dir() {
                    if !platform::is_protected_path(&path.to_string_lossy()) && !platform::is_scan_skip_dir(&path) {
                        stack.push(path);
                    }
                    continue;
                }
                if !ft.is_file() {
                    continue;
                }
                scanned += 1;
                if throttle.ready() {
                    queue.emit(
                        json!({
                            "type": "progress",
                            "phase": "walk",
                            "current": path.to_string_lossy(),
                            "scanned": scanned,
                            "candidates": out.len(),
                        })
                        .to_string(),
                    );
                }
                let Some(ext) = path.extension().map(|e| e.to_string_lossy().to_lowercase()) else { continue };
                if !extensions.iter().any(|e| *e == ext) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                let size = meta.len();
                if size < min_size || size == 0 {
                    continue;
                }
                let (mtime_ns, mtime_ms) = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| (d.as_nanos() as i64, d.as_millis() as i64))
                    .unwrap_or((0, 0));
                out.push(Candidate { path: path.to_string_lossy().to_string(), size, mtime_ns, mtime_ms });
            }
        }
    }
    (out, scanned, skipped_links)
}

fn run_scan(queue: Arc<EventQueue>, cancel: &AtomicBool, options: &Value) {
    let started = Instant::now();
    let dirs: Vec<PathBuf> = options
        .get("dirs")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(PathBuf::from).collect())
        .filter(|v: &Vec<PathBuf>| !v.is_empty())
        .unwrap_or_else(|| platform::default_duplicate_dirs().into_iter().map(PathBuf::from).collect());
    let min_size = options.get("min_size").and_then(|v| v.as_u64()).unwrap_or(1);
    let extensions: Vec<String> = options
        .get("extensions")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_lowercase()).collect())
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_EXTENSIONS.iter().map(|s| s.to_string()).collect());
    let cache_db = options
        .get("cache_db")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .unwrap_or_else(|| platform::cache_dir().join("hash_cache.db"));

    // Level 1: walk + group by size.
    let (candidates, scanned, skipped_links) = collect_candidates(&dirs, &extensions, min_size, &queue, cancel);
    if cancel.load(Ordering::Relaxed) {
        queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
        return;
    }
    let mut by_size: HashMap<u64, Vec<Candidate>> = HashMap::new();
    for c in candidates {
        by_size.entry(c.size).or_default().push(c);
    }
    let level1: Vec<Candidate> = by_size.into_values().filter(|v| v.len() >= 2).flatten().collect();
    let level1_count = level1.len() as u64;

    let cache = match HashCache::open(&cache_db) {
        Ok(c) => c,
        Err(msg) => {
            queue.emit(json!({"type": "error", "message": msg}).to_string());
            return;
        }
    };

    // Level 2: partial hash (head + tail 4KB).
    let mut partial_hashes: HashMap<String, String> = HashMap::new();
    let mut cache_hits = 0u64;
    let mut partial_groups: HashMap<(u64, String), Vec<Candidate>> = HashMap::new();
    for (idx, c) in level1.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
            return;
        }
        let (cached_partial, cached_full) = cache.lookup(c);
        let hash = if let Some(p) = cached_partial {
            cache_hits += 1;
            p
        } else if let Some(f) = cached_full {
            cache_hits += 1;
            f
        } else {
            match partial_hash(Path::new(&c.path), c.size) {
                Ok(h) => {
                    cache.store_partial(c, &h);
                    h
                }
                Err(_) => continue,
            }
        };
        partial_hashes.insert(c.path.clone(), hash.clone());
        partial_groups.entry((c.size, hash)).or_default().push(c.clone());
        if idx % 16 == 0 {
            queue.emit(
                json!({
                    "type": "progress",
                    "phase": "partial",
                    "current": c.path,
                    "done": idx as u64 + 1,
                    "total": level1_count,
                    "groups": partial_groups.values().filter(|v| v.len() > 1).count(),
                })
                .to_string(),
            );
        }
    }
    let level2: Vec<Candidate> = partial_groups.into_values().filter(|v| v.len() >= 2).flatten().collect();
    let level2_count = level2.len() as u64;

    // Level 3: full hash.
    let mut final_groups: HashMap<String, Vec<Candidate>> = HashMap::new();
    for (idx, c) in level2.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
            return;
        }
        let (_, cached_full) = cache.lookup(c);
        let hash = if let Some(f) = cached_full {
            cache_hits += 1;
            f
        } else {
            match full_hash(Path::new(&c.path)) {
                Ok(h) => {
                    cache.store_full(c, &h);
                    h
                }
                Err(_) => continue,
            }
        };
        final_groups.entry(hash).or_default().push(c.clone());
        if idx % 4 == 0 || idx + 1 == level2.len() {
            queue.emit(
                json!({
                    "type": "progress",
                    "phase": "full",
                    "current": c.path,
                    "done": idx as u64 + 1,
                    "total": level2_count,
                    "groups": final_groups.values().filter(|v| v.len() > 1).count(),
                })
                .to_string(),
            );
        }
    }

    let mut groups: Vec<Value> = Vec::new();
    let mut total_wasted = 0u64;
    let mut duplicate_files = 0u64;
    for (hash, mut files) in final_groups {
        if files.len() < 2 {
            continue;
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let size = files[0].size;
        let wasted = size * (files.len() as u64 - 1);
        total_wasted += wasted;
        duplicate_files += files.len() as u64 - 1;
        let file_json: Vec<Value> = files
            .iter()
            .map(|f| json!({"path": f.path, "size": f.size, "modified_ms": f.mtime_ms}))
            .collect();
        groups.push(json!({
            "hash": hash,
            "size": size,
            "wasted_bytes": wasted,
            "files": file_json,
        }));
    }
    groups.sort_by(|a, b| b["wasted_bytes"].as_u64().cmp(&a["wasted_bytes"].as_u64()));

    queue.emit(
        json!({
            "type": "done",
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "groups": groups,
            "groups_count": groups.len(),
            "duplicate_files": duplicate_files,
            "total_wasted_bytes": total_wasted,
            "scanned_files": scanned,
            "level1_candidates": level1_count,
            "level2_candidates": level2_count,
            "hash_cache_hits": cache_hits,
            "skipped_links": skipped_links,
            "cache_db": cache_db.to_string_lossy(),
            "dirs": dirs.iter().map(|d| d.to_string_lossy().to_string()).collect::<Vec<_>>(),
            "extensions": extensions,
        })
        .to_string(),
    );
}

pub struct DuplicateTask {
    queue: Arc<EventQueue>,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for DuplicateTask {
    fn default() -> Self {
        Self::new()
    }
}

impl DuplicateTask {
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

impl Drop for DuplicateTask {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        // Detach instead of joining: Drop may run on the UI thread when an engine
        // handle is destroyed; workers observe cancel and exit on their own.
        let handle = self.worker.lock().unwrap().take();
        drop(handle);
    }
}

impl CleanerTask for DuplicateTask {
    fn id(&self) -> &'static str {
        "duplicates"
    }
    fn display_name(&self) -> &'static str {
        "重复文件"
    }
    fn category(&self) -> CleanCategory {
        CleanCategory::Duplicate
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

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("devcleaner_dup_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_duplicates_in_two_funnel_levels_and_uses_cache() {
        let root = temp_dir("scan");
        fs::create_dir_all(root.join("sub")).unwrap();
        let content: Vec<u8> = (0..3000u32).map(|i| (i % 251) as u8).collect();
        fs::write(root.join("a.pdf"), &content).unwrap();
        fs::write(root.join("sub").join("b.pdf"), &content).unwrap();
        // Same size but different content -> must not be reported.
        let mut other = content.clone();
        other[1500] ^= 0xFF;
        fs::write(root.join("c.pdf"), &other).unwrap();
        // Unrelated extension ignored.
        fs::write(root.join("d.txt"), &content).unwrap();

        let db = root.join("cache").join("hash.db");
        let task = DuplicateTask::new();
        let options = json!({"dirs": [root.to_string_lossy()], "cache_db": db.to_string_lossy()});
        assert!(task.start_scan(ScanRequest { options: options.clone(), ..Default::default() }, None));
        let events: Vec<Value> = task.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let done = events.iter().find(|e| e["type"] == "done").expect("done event");
        let groups = done["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 1, "done={done}");
        assert_eq!(groups[0]["files"].as_array().unwrap().len(), 2);
        assert_eq!(groups[0]["wasted_bytes"], 3000);
        assert_eq!(done["level1_candidates"], 3);
        assert_eq!(done["level2_candidates"], 2);

        // Second scan should hit the SQLite hash cache.
        assert!(task.start_scan(ScanRequest { options, ..Default::default() }, None));
        let events2: Vec<Value> = task.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let done2 = events2.iter().find(|e| e["type"] == "done").expect("done event 2");
        assert_eq!(done2["groups"].as_array().unwrap().len(), 1);
        assert!(done2["hash_cache_hits"].as_u64().unwrap() >= 2, "done2={done2}");
        let _ = fs::remove_dir_all(&root);
    }
}
