//! Execution tasks: move selected paths to the system trash, run an
//! allow-listed native cleanup command from a rule file, or execute a plan
//! through the elevated helper. Every task supports `dry_run` and appends to
//! the operation log.

use crate::dev_cache::measure_dir;
use crate::event::EventQueue;
use crate::exec::run_capture;
use crate::oplog;
use crate::platform;
use crate::task::{CleanCategory, CleanerTask, EventSink, ScanRequest};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Shared scaffolding for background tasks that own an EventQueue + worker.
macro_rules! task_scaffold {
    ($name:ident, $id:literal, $display:literal, $category:expr, $runner:expr) => {
        pub struct $name {
            queue: Arc<EventQueue>,
            running: Arc<AtomicBool>,
            cancel: Arc<AtomicBool>,
            worker: Mutex<Option<JoinHandle<()>>>,
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl $name {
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
                let runner = $runner;
                let handle = std::thread::spawn(move || {
                    runner(queue.clone(), &cancel, &options);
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

        impl Drop for $name {
            fn drop(&mut self) {
                self.cancel.store(true, Ordering::SeqCst);
        // Detach instead of joining: Drop may run on the UI thread when an engine
        // handle is destroyed; workers observe cancel and exit on their own.
        let handle = self.worker.lock().unwrap().take();
        drop(handle);
            }
        }

        impl CleanerTask for $name {
            fn id(&self) -> &'static str {
                $id
            }
            fn display_name(&self) -> &'static str {
                $display
            }
            fn category(&self) -> CleanCategory {
                $category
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
    };
}

fn path_size(path: &Path, cancel: &AtomicBool) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_dir() {
        let (_, bytes) = measure_dir(path, cancel);
        bytes
    } else {
        meta.len()
    }
}

fn run_trash(queue: Arc<EventQueue>, cancel: &AtomicBool, options: &Value) {
    let started = Instant::now();
    let dry_run = options.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
    let paths: Vec<String> = options
        .get("paths")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect())
        .unwrap_or_default();
    let total = paths.len();
    let mut trashed = 0u64;
    let mut would_trash = 0u64;
    let mut freed = 0u64;
    let mut failed: Vec<Value> = Vec::new();

    for (index, raw) in paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            queue.emit(
                json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64, "trashed": trashed, "freed_bytes": freed})
                    .to_string(),
            );
            return;
        }
        queue.emit(
            json!({"type": "progress", "current": raw, "done": index, "total": total, "freed_bytes": freed})
                .to_string(),
        );
        let path = Path::new(raw);
        if platform::is_protected_path(raw) {
            let msg = "受保护的系统核心目录，已拒绝删除";
            failed.push(json!({"path": raw, "error": msg}));
            oplog::append(if dry_run { "dry_run_trash" } else { "trash" }, raw, false, 0, msg, None);
            continue;
        }
        if platform::is_link_like(path) {
            let msg = "符号链接 / 重解析点已跳过";
            failed.push(json!({"path": raw, "error": msg}));
            oplog::append(if dry_run { "dry_run_trash" } else { "trash" }, raw, false, 0, msg, None);
            continue;
        }
        if !path.exists() {
            let msg = "路径不存在";
            failed.push(json!({"path": raw, "error": msg}));
            oplog::append(if dry_run { "dry_run_trash" } else { "trash" }, raw, false, 0, msg, None);
            continue;
        }
        let bytes = path_size(path, cancel);
        if dry_run {
            would_trash += 1;
            freed += bytes;
            oplog::append("dry_run_trash", raw, true, bytes, "预演：将移入系统回收站", None);
            continue;
        }
        match platform::move_to_trash(path) {
            Ok(()) => {
                trashed += 1;
                freed += bytes;
                oplog::append("trash", raw, true, bytes, "已移入系统回收站", None);
            }
            Err(err) => {
                oplog::append("trash", raw, false, 0, &err, None);
                failed.push(json!({"path": raw, "error": err}));
            }
        }
    }

    queue.emit(
        json!({
            "type": "done",
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "dry_run": dry_run,
            "trashed": trashed,
            "would_trash": would_trash,
            "freed_bytes": freed,
            "failed": failed,
            "total": total,
        })
        .to_string(),
    );
}

fn run_command(queue: Arc<EventQueue>, _cancel: &AtomicBool, options: &Value) {
    let started = Instant::now();
    let dry_run = options.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
    let args: Vec<String> = options
        .get("args")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect())
        .unwrap_or_default();
    let label = options.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let cmd_text = args.join(" ");
    queue.emit(json!({"type": "progress", "current": cmd_text, "label": label}).to_string());
    if dry_run {
        let message = format!("预演：将执行 `{}`", cmd_text);
        oplog::append("dry_run_command", &cmd_text, true, 0, &message, None);
        queue.emit(
            json!({
                "type": "done",
                "success": true,
                "dry_run": true,
                "code": 0,
                "output": "",
                "message": message,
                "elapsed_ms": started.elapsed().as_millis() as u64,
            })
            .to_string(),
        );
        return;
    }
    match run_capture(&args, 600_000) {
        Ok(output) => {
            let tail: String = output.chars().rev().take(2000).collect::<String>().chars().rev().collect();
            let message = format!("已执行 `{}`", cmd_text);
            oplog::append("run_command", &cmd_text, true, 0, &message, None);
            queue.emit(
                json!({
                    "type": "done",
                    "success": true,
                    "dry_run": false,
                    "code": 0,
                    "output": tail,
                    "message": message,
                    "elapsed_ms": started.elapsed().as_millis() as u64,
                })
                .to_string(),
            );
        }
        Err(message) => {
            oplog::append("run_command", &cmd_text, false, 0, &message, None);
            queue.emit(
                json!({
                    "type": "done",
                    "success": false,
                    "dry_run": false,
                    "code": -1,
                    "output": "",
                    "message": message,
                    "elapsed_ms": started.elapsed().as_millis() as u64,
                })
                .to_string(),
            );
        }
    }
}

fn run_helper(queue: Arc<EventQueue>, cancel: &AtomicBool, options: &Value) {
    let started = Instant::now();
    let dry_run = options.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
    let actions: Vec<Value> = options.get("actions").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if actions.is_empty() {
        queue.emit(json!({"type": "error", "message": "没有可执行的提权动作"}).to_string());
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let tmp_dir = platform::cache_dir().join("helper_tmp");
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        queue.emit(json!({"type": "error", "message": format!("无法创建提权临时目录：{}", err)}).to_string());
        return;
    }
    let plan_path = tmp_dir.join(format!("plan_{}_{}.json", std::process::id(), stamp));
    let result_path = tmp_dir.join(format!("result_{}_{}.json", std::process::id(), stamp));
    let _ = fs::remove_file(&result_path);

    let plan = json!({"dry_run": dry_run, "actions": actions});
    if let Err(err) = fs::write(&plan_path, plan.to_string()) {
        queue.emit(json!({"type": "error", "message": format!("无法写入提权计划：{}", err)}).to_string());
        return;
    }

    let label = actions
        .iter()
        .map(|a| {
            format!(
                "{} {}",
                a.get("kind").and_then(|v| v.as_str()).unwrap_or(""),
                a.get("target").and_then(|v| v.as_str()).unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    queue.emit(json!({"type": "progress", "current": label, "done": 0, "total": 1}).to_string());

    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&plan_path);
        queue.emit(json!({"type": "cancelled", "elapsed_ms": started.elapsed().as_millis() as u64}).to_string());
        return;
    }

    let outcome = platform::run_elevated_helper(&plan_path, &result_path, 600_000);
    let _ = fs::remove_file(&plan_path);

    match outcome {
        Ok(result_text) => {
            let _ = fs::remove_file(&result_path);
            let parsed: Value = serde_json::from_str(&result_text).unwrap_or_else(|_| json!({"ok": false, "error": "结果 JSON 解析失败", "results": []}));
            let ok = parsed.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            let results = parsed.get("results").cloned().unwrap_or_else(|| json!([]));
            let error_text = parsed.get("error").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let summary = if !error_text.is_empty() {
                error_text
            } else if ok {
                format!("提权清理完成（{} 个动作）", results.as_array().map(|a| a.len()).unwrap_or(0))
            } else {
                "提权清理部分失败，请查看明细".to_string()
            };
            oplog::append(
                if dry_run { "dry_run_helper" } else { "helper" },
                &label,
                ok,
                0,
                &summary,
                Some(json!({"results": results})),
            );
            queue.emit(
                json!({
                    "type": "done",
                    "success": ok,
                    "dry_run": dry_run,
                    "message": summary,
                    "results": results,
                    "elapsed_ms": started.elapsed().as_millis() as u64,
                })
                .to_string(),
            );
        }
        Err(err) => {
            let _ = fs::remove_file(&result_path);
            oplog::append(
                if dry_run { "dry_run_helper" } else { "helper" },
                &label,
                false,
                0,
                &err,
                None,
            );
            queue.emit(
                json!({
                    "type": "done",
                    "success": false,
                    "dry_run": dry_run,
                    "message": err,
                    "results": [],
                    "elapsed_ms": started.elapsed().as_millis() as u64,
                })
                .to_string(),
            );
        }
    }
}

task_scaffold!(TrashTask, "trash", "移入回收站", CleanCategory::Trash, run_trash);
task_scaffold!(RunCommandTask, "run_command", "执行清理命令", CleanCategory::Trash, run_command);
task_scaffold!(HelperTask, "privileged_helper", "提权执行清理", CleanCategory::Trash, run_helper);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trash_dry_run_keeps_files_and_reports_potential_bytes() {
        let dir = std::env::temp_dir().join(format!("devcleaner_dryrun_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.bin");
        fs::write(&file, vec![0u8; 512]).unwrap();

        let task = TrashTask::new();
        let options = json!({"paths": [file.to_string_lossy()], "dry_run": true});
        assert!(task.start_scan(ScanRequest { options, ..Default::default() }, None));
        let events: Vec<Value> = task.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let done = events.iter().find(|e| e["type"] == "done").expect("done event");
        assert_eq!(done["dry_run"], true);
        assert_eq!(done["would_trash"], 1);
        assert_eq!(done["trashed"], 0);
        assert_eq!(done["freed_bytes"], 512);
        assert!(file.exists(), "dry-run must not touch the file");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn trash_refuses_protected_paths_even_in_real_mode() {
        let target = if cfg!(windows) { "C:\\Windows\\System32" } else { "/etc" };
        let task = TrashTask::new();
        let options = json!({"paths": [target], "dry_run": false});
        assert!(task.start_scan(ScanRequest { options, ..Default::default() }, None));
        let events: Vec<Value> = task.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let done = events.iter().find(|e| e["type"] == "done").expect("done event");
        assert_eq!(done["trashed"], 0);
        assert_eq!(done["failed"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn run_command_dry_run_does_not_execute() {
        let task = RunCommandTask::new();
        // A command that would create a marker file if it actually ran.
        let dir = std::env::temp_dir().join(format!("devcleaner_cmddry_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("marker.txt");
        let shell_cmd = if cfg!(windows) {
            vec!["cmd".to_string(), "/C".to_string(), format!("echo x > \"{}\"", marker.to_string_lossy())]
        } else {
            vec!["sh".to_string(), "-c".to_string(), format!("touch '{}'", marker.to_string_lossy())]
        };
        let options = json!({"args": shell_cmd, "dry_run": true});
        assert!(task.start_scan(ScanRequest { options, ..Default::default() }, None));
        let events: Vec<Value> = task.drain().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let done = events.iter().find(|e| e["type"] == "done").expect("done event");
        assert_eq!(done["dry_run"], true);
        assert_eq!(done["success"], true);
        assert!(!marker.exists(), "dry-run command must not execute");
        let _ = fs::remove_dir_all(&dir);
    }
}
