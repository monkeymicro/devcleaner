//! Allow-listed privileged helper protocol.
//!
//! The Flutter app never runs as administrator/root. When the user explicitly
//! confirms a system-level action (e.g. removing an old driver package), the
//! main process writes a plan JSON file and launches the lightweight
//! `devcleaner_helper` executable via UAC (`runas`) on Windows or `pkexec` on
//! Linux. The helper validates every action against a strict allow-list,
//! executes it, logs the outcome and writes a result JSON file back.

use serde_json::{json, Value};
use std::fs;
use std::path::Path;

/// Only `oem<digits>.inf` is accepted; never trusts arbitrary INF names.
pub fn is_valid_oem_inf(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("oem") else { return false };
    let Some(digits) = rest.strip_suffix(".inf") else { return false };
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) && digits.len() <= 6
}

/// Runs a single validated action and returns (ok, message).
fn execute_action(kind: &str, target: &str, dry_run: bool) -> (bool, String) {
    match kind {
        "delete_driver" => {
            if !is_valid_oem_inf(target) {
                return (false, format!("拒绝执行：非法的驱动发布名 `{}`", target));
            }
            if dry_run {
                return (true, format!("预演：将执行 pnputil /delete-driver {}", target));
            }
            if !cfg!(windows) {
                return (false, "delete_driver 仅支持 Windows".to_string());
            }
            match crate::exec::run_capture(&["pnputil".into(), "/delete-driver".into(), target.into()], 120_000) {
                Ok(out) => {
                    let tail: String = out.chars().rev().take(400).collect::<String>().chars().rev().collect();
                    (true, format!("pnputil 已删除 {}：{}", target, tail.trim()))
                }
                Err(err) => (false, err),
            }
        }
        "apt_autoremove" => {
            if dry_run {
                return (true, "预演：将执行 apt-get -y autoremove --purge".to_string());
            }
            if cfg!(windows) {
                return (false, "apt_autoremove 仅支持 Linux".to_string());
            }
            match crate::exec::run_capture(&["apt-get".into(), "-y".into(), "autoremove".into(), "--purge".into()], 600_000) {
                Ok(out) => (true, format!("apt-get autoremove 完成：{}", out.lines().last().unwrap_or(""))),
                Err(err) => (false, err),
            }
        }
        "apt_clean" => {
            if dry_run {
                return (true, "预演：将执行 apt-get clean".to_string());
            }
            if cfg!(windows) {
                return (false, "apt_clean 仅支持 Linux".to_string());
            }
            match crate::exec::run_capture(&["apt-get".into(), "clean".into()], 300_000) {
                Ok(_) => (true, "apt-get clean 完成".to_string()),
                Err(err) => (false, err),
            }
        }
        other => (false, format!("拒绝执行：不在允许列表内的动作 `{}`", other)),
    }
}

/// Entry point used by the helper binary. Returns a process exit code.
pub fn run_helper(plan_path: &Path, result_path: &Path) -> i32 {
    let plan_text = match fs::read_to_string(plan_path) {
        Ok(t) => t,
        Err(err) => {
            let _ = write_result(result_path, &json!({"ok": false, "error": format!("无法读取计划文件：{}", err), "results": []}));
            return 2;
        }
    };
    let plan: Value = match serde_json::from_str(&plan_text) {
        Ok(v) => v,
        Err(err) => {
            let _ = write_result(result_path, &json!({"ok": false, "error": format!("计划 JSON 解析失败：{}", err), "results": []}));
            return 2;
        }
    };
    let dry_run = plan.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
    let actions = plan.get("actions").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if actions.is_empty() {
        let _ = write_result(result_path, &json!({"ok": false, "error": "计划中没有可执行动作", "results": []}));
        return 2;
    }

    let mut results = Vec::new();
    let mut all_ok = true;
    for action in actions {
        let kind = action.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let target = action.get("target").and_then(|v| v.as_str()).unwrap_or("");
        let label = action.get("label").and_then(|v| v.as_str()).unwrap_or("");
        let (ok, message) = execute_action(kind, target, dry_run);
        if !ok {
            all_ok = false;
        }
        results.push(json!({
            "kind": kind,
            "target": target,
            "label": label,
            "ok": ok,
            "message": message,
        }));
    }
    let _ = write_result(result_path, &json!({"ok": all_ok, "dry_run": dry_run, "results": results}));
    if all_ok {
        0
    } else {
        1
    }
}

fn write_result(path: &Path, value: &Value) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(path, serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oem_validation_rejects_traversal_and_junk() {
        assert!(is_valid_oem_inf("oem12.inf"));
        assert!(is_valid_oem_inf("OEM001.INF"));
        assert!(!is_valid_oem_inf("oem.inf"));
        assert!(!is_valid_oem_inf("oem12.inf /force"));
        assert!(!is_valid_oem_inf("../oem12.inf"));
        assert!(!is_valid_oem_inf("oem12_extra.inf"));
        assert!(!is_valid_oem_inf("oem1234567.inf"));
    }

    #[test]
    fn helper_rejects_unknown_action_and_honours_dry_run() {
        let dir = std::env::temp_dir().join(format!("devcleaner_helper_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let plan = dir.join("plan.json");
        let result = dir.join("result.json");
        fs::write(&plan, r#"{"dry_run": true, "actions": [{"kind": "delete_driver", "target": "oem99.inf"}]}"#).unwrap();
        assert_eq!(run_helper(&plan, &result), 0);
        let v: Value = serde_json::from_str(&fs::read_to_string(&result).unwrap()).unwrap();
        assert_eq!(v["ok"], true);
        assert!(v["results"][0]["message"].as_str().unwrap().contains("预演"));

        fs::write(&plan, r#"{"actions": [{"kind": "format_disk", "target": "/dev/sda"}]}"#).unwrap();
        assert_eq!(run_helper(&plan, &result), 1);
        let v: Value = serde_json::from_str(&fs::read_to_string(&result).unwrap()).unwrap();
        assert_eq!(v["ok"], false);
        assert!(v["results"][0]["message"].as_str().unwrap().contains("拒绝执行"));
        let _ = fs::remove_dir_all(&dir);
    }
}
