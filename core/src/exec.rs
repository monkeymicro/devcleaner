//! Safe subprocess helper with timeout and no console flash on Windows.

use crate::platform;
use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Awaits `child` until exit or timeout. On timeout the child is killed.
fn wait_with_timeout(child: &mut std::process::Child, timeout_ms: u64, program: &str) -> Result<std::process::ExitStatus, String> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                if started.elapsed() > Duration::from_millis(timeout_ms) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("命令 `{}` 执行超时", program));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("等待命令失败：{}", e));
            }
        }
    }
}

/// Runs an allow-listed command and returns stdout. stdout/stderr are drained
/// on dedicated threads so large outputs can never block the child on a full
/// pipe buffer while we wait for it to exit.
pub fn run_capture(args: &[String], timeout_ms: u64) -> Result<String, String> {
    if args.is_empty() || args[0].trim().is_empty() {
        return Err("命令为空".to_string());
    }
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    platform::apply_no_window(&mut cmd);

    let mut child = cmd.spawn().map_err(|e| format!("无法启动 `{}`：{}", args[0], e))?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let status = wait_with_timeout(&mut child, timeout_ms, &args[0]);
    let stdout_bytes = out_thread.join().unwrap_or_default();
    let stderr_bytes = err_thread.join().unwrap_or_default();
    let status = status?;

    if status.success() {
        Ok(String::from_utf8_lossy(&stdout_bytes).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        Err(format!(
            "命令 `{}` 退出码 {:?}：{}",
            args[0],
            status.code(),
            stderr.trim().chars().take(300).collect::<String>()
        ))
    }
}
