//! Append-only JSON-lines operation log stored under the platform cache dir.

use crate::platform;
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn log_dir() -> PathBuf {
    platform::cache_dir().join("logs")
}

pub fn log_path() -> PathBuf {
    log_dir().join("operations.log")
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Appends one entry. `action` is one of trash / dry_run_trash / run_command /
/// dry_run_command / helper / dry_run_helper. Failures are swallowed so that
/// logging never breaks a cleanup action.
pub fn append(action: &str, target: &str, ok: bool, bytes: u64, message: &str, extra: Option<Value>) {
    let dir = log_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let mut entry = json!({
        "ts_ms": now_ms(),
        "action": action,
        "target": target,
        "ok": ok,
        "bytes": bytes,
        "message": message,
    });
    if let (Some(Value::Object(extra_map)), Some(map)) = (extra, entry.as_object_mut()) {
        for (k, v) in extra_map {
            map.insert(k, v);
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(file, "{}", entry);
    }
}
