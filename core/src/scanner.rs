//! Multi-threaded directory walker implementing [`CleanerTask`].
//!
//! Emits NDJSON event lines:
//!   {"type":"progress","files":N,"dirs":N,"bytes":N,"current":"..."}
//!   {"type":"done","elapsed_ms":N,"errors":N,"files":N,"dirs":N,"bytes":N,"root":{...}}
//!   {"type":"cancelled","elapsed_ms":N,...}
//!   {"type":"error","message":"..."}

use crate::platform;
use crate::task::{CleanCategory, CleanerTask, EventSink, ScanRequest};
use serde::Serialize;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(80);
const MAX_EVENT_QUEUE: usize = 4096;

#[derive(Debug, Clone, Serialize)]
pub struct TreeNode {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub files: u64,
    pub subdirs: u64,
    pub children: Vec<TreeNode>,
}

#[derive(Debug)]
struct Node {
    name: String,
    path: String,
    parent: Option<usize>,
    depth: usize,
    size: u64,
    files: u64,
}

#[derive(Default)]
struct QueueState {
    queue: VecDeque<usize>,
    active: usize,
}

struct Shared {
    cancel: AtomicBool,
    running: AtomicBool,
    max_depth: AtomicUsize,
    max_nodes: AtomicUsize,
    queue: Mutex<QueueState>,
    queue_cv: Condvar,
    tree: Mutex<Vec<Node>>,
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    errors: AtomicU64,
    current: Mutex<Vec<String>>,
    events: Mutex<VecDeque<String>>,
    events_cv: Condvar,
    sink: Mutex<Option<EventSink>>,
}

impl Shared {
    fn new() -> Self {
        Self {
            cancel: AtomicBool::new(false),
            running: AtomicBool::new(false),
            max_depth: AtomicUsize::new(32),
            max_nodes: AtomicUsize::new(DEFAULT_MAX_TREE_NODES),
            queue: Mutex::new(QueueState::default()),
            queue_cv: Condvar::new(),
            tree: Mutex::new(Vec::new()),
            files: AtomicU64::new(0),
            dirs: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            current: Mutex::new(Vec::new()),
            events: Mutex::new(VecDeque::new()),
            events_cv: Condvar::new(),
            sink: Mutex::new(None),
        }
    }

    fn emit(&self, line: String) {
        let sink = {
            let mut q = self.events.lock().unwrap();
            if q.len() >= MAX_EVENT_QUEUE {
                q.pop_front();
            }
            q.push_back(line.clone());
            self.events_cv.notify_all();
            self.sink.lock().unwrap().clone()
        };
        if let Some(cb) = sink {
            cb(line);
        }
    }

    fn emit_progress(&self) {
        let current = {
            let slots = self.current.lock().unwrap();
            slots.iter().find(|s| !s.is_empty()).cloned().unwrap_or_default()
        };
        let event = serde_json::json!({
            "type": "progress",
            "files": self.files.load(Ordering::Relaxed),
            "dirs": self.dirs.load(Ordering::Relaxed),
            "bytes": self.bytes.load(Ordering::Relaxed),
            "current": current,
        });
        self.emit(event.to_string());
    }
}

struct ChildDir {
    name: String,
    path: String,
}

fn scan_directory(dir: &Path, cancelled: &AtomicBool, errors: &AtomicU64) -> (u64, u64, Vec<ChildDir>) {
    let mut file_count = 0u64;
    let mut byte_count = 0u64;
    let mut children = Vec::new();

    let read_dir = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => {
            errors.fetch_add(1, Ordering::Relaxed);
            return (0, 0, children);
        }
    };

    for entry in read_dir {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                errors.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        };
        let path = entry.path();
        // Never follow symlinks / junctions / reparse points.
        if platform::is_link_like(&path) {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => {
                errors.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        };
        if file_type.is_dir() {
            if platform::is_protected_path(&path.to_string_lossy()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            children.push(ChildDir { name, path: path.to_string_lossy().to_string() });
        } else if file_type.is_file() {
            match entry.metadata() {
                Ok(meta) if meta.is_file() => {
                    file_count += 1;
                    byte_count += meta.len();
                }
                Ok(_) => {}
                Err(_) => {
                    errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
    (file_count, byte_count, children)
}

fn worker(shared: Arc<Shared>, worker_id: usize) {
    loop {
        let idx = {
            let mut q = shared.queue.lock().unwrap();
            loop {
                if shared.cancel.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(idx) = q.queue.pop_front() {
                    q.active += 1;
                    break idx;
                }
                q = shared.queue_cv.wait(q).unwrap();
            }
        };

        let (dir_path, depth) = {
            let tree = shared.tree.lock().unwrap();
            (tree[idx].path.clone(), tree[idx].depth)
        };

        {
            let mut slots = shared.current.lock().unwrap();
            if let Some(slot) = slots.get_mut(worker_id) {
                *slot = dir_path.clone();
            }
        }

        let (local_files, local_bytes, child_dirs) = if depth <= shared.max_depth.load(Ordering::Relaxed) {
            scan_directory(Path::new(&dir_path), &shared.cancel, &shared.errors)
        } else {
            (0, 0, Vec::new())
        };

        let discovered_dirs = child_dirs.len() as u64;
        {
            let mut tree = shared.tree.lock().unwrap();
            tree[idx].size += local_bytes;
            tree[idx].files += local_files;
            if !child_dirs.is_empty() {
                let mut q = shared.queue.lock().unwrap();
                for cd in child_dirs {
                    let child_idx = tree.len();
                    tree.push(Node {
                        name: cd.name,
                        path: cd.path,
                        parent: Some(idx),
                        depth: depth + 1,
                        size: 0,
                        files: 0,
                    });
                    q.queue.push_back(child_idx);
                }
            }
        }

        shared.files.fetch_add(local_files, Ordering::Relaxed);
        shared.bytes.fetch_add(local_bytes, Ordering::Relaxed);
        shared.dirs.fetch_add(discovered_dirs, Ordering::Relaxed);

        {
            let mut q = shared.queue.lock().unwrap();
            q.active -= 1;
            if !q.queue.is_empty() || q.active == 0 {
                shared.queue_cv.notify_all();
            }
        }

        let mut slots = shared.current.lock().unwrap();
        if let Some(slot) = slots.get_mut(worker_id) {
            slot.clear();
        }
    }
}

/// Upper bounds for the serialized tree so the done event stays small enough
/// to decode on the Flutter UI thread without freezing the window.
const MAX_CHILDREN_PER_NODE: usize = 200;
const DEFAULT_MAX_TREE_NODES: usize = 12_000;

/// Aggregates recursive sizes/files and returns per-node total subdir counts.
fn aggregate(nodes: &mut [Node]) -> Vec<u64> {
    // Parents always precede children; reverse sweep accumulates recursively.
    for i in (1..nodes.len()).rev() {
        let (parent, size, files) = (nodes[i].parent, nodes[i].size, nodes[i].files);
        if let Some(p) = parent {
            nodes[p].size += size;
            nodes[p].files += files;
        }
    }
    let mut subdirs = vec![0u64; nodes.len()];
    for i in (1..nodes.len()).rev() {
        if let Some(p) = nodes[i].parent {
            subdirs[p] += subdirs[i] + 1;
        }
    }
    subdirs
}

fn build_children_map(nodes: &[Node]) -> Vec<Vec<usize>> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        if let Some(p) = node.parent {
            if p < nodes.len() {
                children[p].push(i);
            }
        }
    }
    for list in children.iter_mut() {
        list.sort_by(|&a, &b| nodes[b].size.cmp(&nodes[a].size));
    }
    children
}

fn build_tree(
    nodes: &[Node],
    children_map: &[Vec<usize>],
    totals: &[u64],
    idx: usize,
    remaining_depth: usize,
    budget: &mut usize,
    truncated: &mut bool,
) -> TreeNode {
    let mut children = Vec::new();
    if remaining_depth == 0 {
        if !children_map[idx].is_empty() {
            *truncated = true;
        }
    } else {
        for &child in &children_map[idx] {
            if *budget == 0 || children.len() >= MAX_CHILDREN_PER_NODE {
                *truncated = true;
                break;
            }
            *budget -= 1;
            children.push(build_tree(
                nodes,
                children_map,
                totals,
                child,
                remaining_depth - 1,
                budget,
                truncated,
            ));
        }
    }
    TreeNode {
        name: nodes[idx].name.clone(),
        path: nodes[idx].path.clone(),
        size: nodes[idx].size,
        files: nodes[idx].files,
        subdirs: totals[idx],
        children,
    }
}

fn run_monitor(shared: Arc<Shared>, started: Instant) {
    loop {
        thread::sleep(PROGRESS_INTERVAL);
        shared.emit_progress();
        if shared.cancel.load(Ordering::Relaxed) {
            break;
        }
        let q = shared.queue.lock().unwrap();
        if q.active == 0 && q.queue.is_empty() {
            break;
        }
    }
    shared.queue_cv.notify_all();

    let elapsed_ms = started.elapsed().as_millis() as u64;
    shared.emit_progress();

    if shared.cancel.load(Ordering::Relaxed) {
        let event = serde_json::json!({
            "type": "cancelled",
            "elapsed_ms": elapsed_ms,
            "files": shared.files.load(Ordering::Relaxed),
            "dirs": shared.dirs.load(Ordering::Relaxed),
            "bytes": shared.bytes.load(Ordering::Relaxed),
        });
        shared.emit(event.to_string());
    } else {
        let (root, truncated) = {
            let mut tree = shared.tree.lock().unwrap();
            let totals = aggregate(&mut tree);
            let children_map = build_children_map(&tree);
            let max_nodes = shared.max_nodes.load(Ordering::Relaxed).max(1);
            // The root consumes one node of the budget.
            let mut budget = max_nodes.saturating_sub(1);
            let mut truncated = false;
            let root = build_tree(
                &tree,
                &children_map,
                &totals,
                0,
                shared.max_depth.load(Ordering::Relaxed),
                &mut budget,
                &mut truncated,
            );
            (root, truncated || tree.len() > max_nodes)
        };
        let dirs = root.subdirs;
        let event = serde_json::json!({
            "type": "done",
            "elapsed_ms": elapsed_ms,
            "errors": shared.errors.load(Ordering::Relaxed),
            "files": root.files,
            "dirs": dirs,
            "bytes": root.size,
            "truncated": truncated,
            "root": root,
        });
        shared.emit(event.to_string());
    }
    shared.running.store(false, Ordering::SeqCst);
    shared.events_cv.notify_all();
}

pub struct DirectoryScanner {
    shared: Arc<Shared>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl Default for DirectoryScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl DirectoryScanner {
    pub fn new() -> Self {
        Self { shared: Arc::new(Shared::new()), threads: Mutex::new(Vec::new()) }
    }

    fn join_previous(&self) {
        let handles: Vec<JoinHandle<()>> = {
            let mut guard = self.threads.lock().unwrap();
            guard.drain(..).collect()
        };
        for h in handles {
            let _ = h.join();
        }
    }

    pub fn start_scan(&self, request: ScanRequest, sink: Option<EventSink>) -> bool {
        if self.shared.running.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return false;
        }
        self.join_previous();

        self.shared.events.lock().unwrap().clear();
        *self.shared.sink.lock().unwrap() = sink;
        self.shared.tree.lock().unwrap().clear();
        self.shared.queue.lock().unwrap().queue.clear();
        self.shared.queue.lock().unwrap().active = 0;
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.shared.files.store(0, Ordering::Relaxed);
        self.shared.dirs.store(0, Ordering::Relaxed);
        self.shared.bytes.store(0, Ordering::Relaxed);
        self.shared.errors.store(0, Ordering::Relaxed);
        let max_depth = request.max_depth.min(64);
        self.shared.max_depth.store(max_depth, Ordering::Relaxed);
        let max_nodes = request
            .options
            .get("max_nodes")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize)
            .unwrap_or(DEFAULT_MAX_TREE_NODES)
            .clamp(1, 100_000);
        self.shared.max_nodes.store(max_nodes, Ordering::Relaxed);

        let fail = |message: &str| {
            let event = serde_json::json!({"type": "error", "message": message});
            self.shared.emit(event.to_string());
            self.shared.running.store(false, Ordering::SeqCst);
            self.shared.events_cv.notify_all();
            true
        };

        if request.root.is_empty() {
            return fail("扫描路径为空");
        }
        if platform::is_protected_path(&request.root) {
            return fail("该路径位于受保护的系统核心目录内，已拒绝扫描");
        }
        let root_path = PathBuf::from(&request.root);
        if !root_path.exists() {
            return fail("路径不存在或无法访问");
        }
        if !root_path.is_dir() {
            return fail("目标不是目录");
        }
        let final_root = fs::canonicalize(&root_path).unwrap_or(root_path);
        let root_utf8 = final_root.to_string_lossy().to_string();
        let root_name = final_root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| root_utf8.clone());

        {
            let mut tree = self.shared.tree.lock().unwrap();
            tree.push(Node {
                name: root_name,
                path: root_utf8,
                parent: None,
                depth: 0,
                size: 0,
                files: 0,
            });
            self.shared.queue.lock().unwrap().queue.push_back(0);
        }

        let hardware = thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
        let mut worker_count = if request.workers > 0 { request.workers } else { hardware.min(8) };
        worker_count = worker_count.clamp(1, 32);
        *self.shared.current.lock().unwrap() = vec![String::new(); worker_count];

        let mut handles = Vec::with_capacity(worker_count + 1);
        for id in 0..worker_count {
            let shared = Arc::clone(&self.shared);
            handles.push(thread::spawn(move || worker(shared, id)));
        }
        {
            let shared = Arc::clone(&self.shared);
            let started = Instant::now();
            handles.push(thread::spawn(move || run_monitor(shared, started)));
        }
        *self.threads.lock().unwrap() = handles;
        true
    }

    pub fn cancel_scan(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
        self.shared.queue_cv.notify_all();
    }

    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::SeqCst)
    }

    /// Non-blocking: returns all pending NDJSON lines ("" when idle).
    pub fn poll(&self) -> String {
        let mut q = self.shared.events.lock().unwrap();
        let mut out = String::new();
        while let Some(line) = q.pop_front() {
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    /// Blocks up to `timeout_ms` for events, then returns pending NDJSON lines.
    pub fn poll_wait(&self, timeout_ms: u64) -> String {
        {
            let q = self.shared.events.lock().unwrap();
            if q.is_empty() && self.is_running() && timeout_ms > 0 {
                let _ = self.shared.events_cv.wait_timeout(q, Duration::from_millis(timeout_ms)).unwrap();
            }
        }
        self.poll()
    }

    /// Blocks until the scan finished and returns every remaining event line.
    pub fn drain(&self) -> String {
        let mut out = String::new();
        loop {
            out.push_str(&self.poll_wait(50));
            if !self.is_running() {
                out.push_str(&self.poll());
                break;
            }
        }
        out
    }
}

impl CleanerTask for DirectoryScanner {
    fn id(&self) -> &'static str {
        "directory_scan"
    }
    fn display_name(&self) -> &'static str {
        "空间扫描"
    }
    fn category(&self) -> CleanCategory {
        CleanCategory::DirectoryScan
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
        DirectoryScanner::poll(self)
    }
    fn poll_wait(&self, timeout_ms: u64) -> String {
        DirectoryScanner::poll_wait(self, timeout_ms)
    }
    fn drain(&self) -> String {
        DirectoryScanner::drain(self)
    }
}

impl Drop for DirectoryScanner {
    fn drop(&mut self) {
        // Signal cancellation and detach worker threads instead of joining:
        // Drop runs on the Flutter UI thread when destroying an engine handle
        // after page navigation, and must never block the event loop. Threads
        // only hold Arc<Shared>, so detaching is memory-safe.
        self.cancel_scan();
        let handles: Vec<JoinHandle<()>> = self.threads.lock().unwrap().drain(..).collect();
        drop(handles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("devcleaner_test_{}_{}_{}", tag, std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run_scan(root: &Path) -> Vec<serde_json::Value> {
        let scanner = DirectoryScanner::new();
        let req = ScanRequest { root: root.to_string_lossy().to_string(), workers: 2, max_depth: 32, ..Default::default() };
        assert!(scanner.start_scan(req, None));
        scanner.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn scan_reports_sizes_and_tree() {
        let root = temp_root("scan");
        fs::create_dir_all(root.join("a").join("b")).unwrap();
        fs::write(root.join("a").join("b").join("deep.bin"), vec![0u8; 300]).unwrap();
        fs::write(root.join("top.txt"), vec![1u8; 100]).unwrap();

        let events = run_scan(&root);
        let Some(done) = events.iter().find(|e| e["type"] == "done") else {
            panic!("done event missing; events={:?} root={:?}", events, root);
        };
        assert_eq!(done["files"], 2);
        assert_eq!(done["bytes"], 400);
        assert_eq!(done["dirs"], 2);
        let children = done["root"]["children"].as_array().unwrap();
        assert_eq!(children[0]["name"], "a");
        assert_eq!(children[0]["size"], 300);
        assert_eq!(children[0]["children"][0]["name"], "b");
        // progress events must have been streamed
        assert!(events.iter().any(|e| e["type"] == "progress"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protected_paths_are_rejected() {
        let scanner = DirectoryScanner::new();
        let target = if cfg!(windows) { "C:\\Windows\\System32" } else { "/etc" };
        let req = ScanRequest { root: target.to_string(), ..Default::default() };
        assert!(scanner.start_scan(req, None));
        let events: Vec<serde_json::Value> = scanner
            .drain()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert!(events.iter().any(|e| e["type"] == "error"));
        assert!(platform::is_protected_path(target));
        assert!(!platform::is_protected_path(if cfg!(windows) { "D:\\WorkSpace" } else { "/home/user" }));
    }

    #[test]
    fn cancel_stops_scan() {
        let root = temp_root("cancel");
        for i in 0..200 {
            fs::write(root.join(format!("f{}.txt", i)), vec![0u8; 16]).unwrap();
        }
        let scanner = DirectoryScanner::new();
        assert!(scanner.start_scan(ScanRequest { root: root.to_string_lossy().to_string(), ..Default::default() }, None));
        scanner.cancel_scan();
        let events: Vec<serde_json::Value> = scanner
            .drain()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert!(events.iter().any(|e| e["type"] == "cancelled" || e["type"] == "done"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tree_respects_node_budget_and_reports_truncation() {
        let root = temp_root("budget");
        for i in 0..8u64 {
            let dir = root.join(format!("d{}", i));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("f.bin"), vec![0u8; (10 * (i + 1)) as usize]).unwrap();
        }
        let scanner = DirectoryScanner::new();
        let req = ScanRequest {
            root: root.to_string_lossy().to_string(),
            options: serde_json::json!({"max_nodes": 3}),
            ..Default::default()
        };
        assert!(scanner.start_scan(req, None));
        let events: Vec<serde_json::Value> = scanner
            .drain()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let done = events.iter().find(|e| e["type"] == "done").expect("done event");
        fn count(node: &serde_json::Value) -> usize {
            1 + node["children"].as_array().map(|c| c.iter().map(count).sum::<usize>()).unwrap_or(0)
        }
        assert_eq!(done["truncated"], true);
        assert!(count(&done["root"]) <= 3, "serialized tree exceeded budget: {done}");
        assert_eq!(done["dirs"], 8);
        // Largest child stays first (keeps the most useful folders visible).
        assert_eq!(done["root"]["children"][0]["name"], "d7");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn callback_sink_receives_events() {
        let root = temp_root("sink");
        fs::write(root.join("x.bin"), vec![0u8; 10]).unwrap();
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink_lines = Arc::clone(&lines);
        let sink: EventSink = Arc::new(move |line: String| sink_lines.lock().unwrap().push(line));
        let scanner = DirectoryScanner::new();
        assert!(scanner.start_scan(ScanRequest { root: root.to_string_lossy().to_string(), ..Default::default() }, Some(sink)));
        for _ in 0..200 {
            if !scanner.is_running() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let captured = lines.lock().unwrap();
        assert!(captured.iter().any(|l| l.contains("\"done\"")));
        drop(captured);
        let _ = fs::remove_dir_all(&root);
    }
}
