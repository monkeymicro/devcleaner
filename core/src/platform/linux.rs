use std::fs;
use std::path::{Path, PathBuf};

const PROTECTED: &[&str] = &[
    "/usr/bin",
    "/usr/sbin",
    "/etc",
    "/bin",
    "/sbin",
    "/lib",
    "/lib64",
    "/boot",
    "/proc",
    "/sys",
    "/dev",
];

fn normalize(path: &str) -> String {
    let mut s = path.to_string();
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

fn under(child: &str, parent: &str) -> bool {
    if child == parent {
        return true;
    }
    child.len() > parent.len() && child.starts_with(parent) && child.as_bytes()[parent.len()] == b'/'
}

pub fn protected_roots() -> Vec<String> {
    PROTECTED.iter().map(|p| normalize(p)).collect()
}

pub fn is_protected_path(path: &str) -> bool {
    if path.is_empty() {
        return true;
    }
    let norm = normalize(path);
    protected_roots().iter().any(|root| under(&norm, root))
}

pub fn is_link_like(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(meta) => meta.file_type().is_symlink(),
        Err(_) => false,
    }
}

pub fn default_scan_root() -> String {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| ".".to_string())
}

pub fn is_system_protected_dir(path: &Path) -> bool {
    is_protected_path(&path.to_string_lossy())
}

/// Virtual filesystems and system directories skipped when walking a whole
/// mount point for installers or duplicate files.
pub fn is_scan_skip_dir(path: &Path) -> bool {
    let s = path.to_string_lossy();
    ["/proc", "/sys", "/dev", "/run", "/snap", "/lost+found"]
        .iter()
        .any(|p| s == *p || s.starts_with(&format!("{}/", p)))
}

pub fn default_installer_dirs() -> Vec<String> {
    let home = PathBuf::from(default_scan_root());
    vec![
        home.join("Downloads").to_string_lossy().to_string(),
        home.join("Desktop").to_string_lossy().to_string(),
    ]
}

pub fn default_duplicate_dirs() -> Vec<String> {
    let home = PathBuf::from(default_scan_root());
    ["Documents", "Downloads", "Pictures", "Desktop"]
        .iter()
        .map(|d| home.join(d).to_string_lossy().to_string())
        .collect()
}

pub fn cache_dir() -> PathBuf {
    let home = PathBuf::from(default_scan_root());
    home.join(".cache").join("devcleaner")
}

pub fn apply_no_window(_cmd: &mut std::process::Command) {}

fn url_encode_path(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Moves a file or directory to the freedesktop.org Trash
/// (~/.local/share/Trash/{files,info}).
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    let abs = std::fs::canonicalize(path).map_err(|e| format!("无法定位路径：{}", e))?;
    let home = PathBuf::from(default_scan_root());
    let trash_root = home.join(".local").join("share").join("Trash");
    let files_dir = trash_root.join("files");
    let info_dir = trash_root.join("info");
    fs::create_dir_all(&files_dir).map_err(|e| format!("无法创建回收站目录：{}", e))?;
    fs::create_dir_all(&info_dir).map_err(|e| format!("无法创建回收站目录：{}", e))?;

    let base_name = abs
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "路径没有文件名".to_string())?;
    let mut candidate = base_name.clone();
    let mut counter = 1;
    while files_dir.join(&candidate).exists() || info_dir.join(format!("{}.trashinfo", candidate)).exists() {
        candidate = format!("{}.{}", base_name, counter);
        counter += 1;
        if counter > 10_000 {
            return Err("回收站中同名文件过多".to_string());
        }
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let info = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        url_encode_path(&abs.to_string_lossy()),
        format_utc(now)
    );
    fs::write(info_dir.join(format!("{}.trashinfo", candidate)), info)
        .map_err(|e| format!("无法写入回收站信息：{}", e))?;
    fs::rename(&abs, files_dir.join(&candidate)).map_err(|e| format!("移入回收站失败：{}", e))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Phase 3 platform collectors
// ---------------------------------------------------------------------------

pub fn collect_installed_apps() -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(out) = crate::exec::run_capture(
        &["dpkg-query".into(), "-W".into(), "-f=${Package}\\t${Status}\\t${binary:Summary}\\n".into()],
        20_000,
    ) {
        for line in out.lines() {
            let mut parts = line.splitn(3, '\t');
            let pkg = parts.next().unwrap_or("");
            let status = parts.next().unwrap_or("");
            let summary = parts.next().unwrap_or("");
            if status.contains("install ok installed") {
                names.push(pkg.to_string());
                if !summary.is_empty() {
                    names.push(summary.to_string());
                }
            }
        }
    }
    if let Ok(out) = crate::exec::run_capture(&["flatpak".into(), "list".into(), "--app".into(), "--columns=name".into()], 10_000) {
        for line in out.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
            names.push(line.to_string());
        }
    }
    if let Ok(out) = crate::exec::run_capture(&["snap".into(), "list".into()], 10_000) {
        for line in out.lines().skip(1) {
            if let Some(first) = line.split_whitespace().next() {
                names.push(first.to_string());
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

pub fn orphan_roots() -> Vec<String> {
    let home = PathBuf::from(default_scan_root());
    vec![
        home.join(".config").to_string_lossy().to_string(),
        home.join(".local").join("share").to_string_lossy().to_string(),
    ]
}

pub fn orphan_skip_names() -> &'static [&'static str] {
    &[
        "dconf",
        "ibus",
        "pulse",
        "fontconfig",
        "gvfs-metadata",
        "systemd",
        "gnome-session",
        "update-notifier",
        "nautilus",
        "mozilla",
        "applications",
        "mime",
        "icons",
        "themes",
        "fonts",
        "recently-used.xbel",
    ]
}

fn uname_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease").map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn collect_toolchain_groups() -> Vec<crate::toolchains::ToolchainGroup> {
    use crate::dev_cache::measure_dir;
    use crate::toolchains::{ToolchainGroup, VersionEntry};
    let never = std::sync::atomic::AtomicBool::new(false);
    let mut groups: Vec<ToolchainGroup> = Vec::new();

    // --- 1. Old kernels via dpkg -------------------------------------------
    if let Ok(out) = crate::exec::run_capture(
        &["dpkg-query".into(), "-W".into(), "-f=${Package}\\t${Status}\\n".into(), "linux-image-*".into()],
        15_000,
    ) {
        let running = uname_release();
        let mut versions = Vec::new();
        for line in out.lines() {
            let mut parts = line.splitn(2, '\t');
            let pkg = parts.next().unwrap_or("");
            let status = parts.next().unwrap_or("");
            if !status.contains("install ok installed") {
                continue;
            }
            let Some(ver) = pkg.strip_prefix("linux-image-") else { continue };
            if ver == running || ver.contains("unsigned") {
                continue;
            }
            let modules = PathBuf::from("/lib/modules").join(ver);
            let (_, bytes) = if modules.exists() { measure_dir(&modules, &never) } else { (0, 0) };
            versions.push(VersionEntry {
                version: ver.to_string(),
                path: modules.to_string_lossy().to_string(),
                bytes,
                action_kind: "guide".to_string(),
                command: Vec::new(),
                guide: "运行 sudo apt autoremove --purge 清理旧内核与孤立驱动模块（需要管理员权限）。".to_string(),
                detail: format!("内核包：{}（当前运行 {}）", pkg, running),
                open_path: if modules.is_dir() { modules.to_string_lossy().to_string() } else { String::new() },
            });
        }
        if !versions.is_empty() {
            groups.push(ToolchainGroup { toolchain: "Linux 内核".to_string(), kind: "toolchain".to_string(), versions });
        }
    }

    // --- 2. CUDA under /usr/local/cuda-* ------------------------------------
    let cuda_root = Path::new("/usr/local");
    if let Ok(rd) = fs::read_dir(cuda_root) {
        let current = fs::canonicalize("/usr/local/cuda").ok();
        let mut versions = Vec::new();
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(ver) = name.strip_prefix("cuda-") else { continue };
            let path = entry.path();
            let is_current = current.as_ref().map(|c| c == &path).unwrap_or(false);
            let (_, bytes) = measure_dir(&path, &never);
            versions.push(VersionEntry {
                version: if is_current { format!("{} (当前默认)", ver) } else { ver.to_string() },
                path: path.to_string_lossy().to_string(),
                bytes,
                action_kind: "guide".to_string(),
                command: Vec::new(),
                guide: format!("不做静默删除：运行 sudo /usr/local/{}/bin/cuda-uninstaller 或使用 apt remove 卸载对应 CUDA 包。", name),
                detail: format!("CUDA 安装目录：{}", path.to_string_lossy()),
                open_path: path.to_string_lossy().to_string(),
            });
        }
        if !versions.is_empty() {
            versions.sort_by(|a, b| b.version.cmp(&a.version));
            groups.push(ToolchainGroup { toolchain: "CUDA Toolkit".to_string(), kind: "toolchain".to_string(), versions });
        }
    }

    // --- 3. Multiple gcc / clang binaries in /usr/bin ------------------------
    for (prefix, label) in [("gcc-", "GCC"), ("clang-", "Clang")] {
        if let Ok(rd) = fs::read_dir("/usr/bin") {
            let mut versions = Vec::new();
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let Some(ver) = name.strip_prefix(prefix) else { continue };
                if ver.is_empty() || !ver.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                versions.push(VersionEntry {
                    version: ver.to_string(),
                    path: entry.path().to_string_lossy().to_string(),
                    bytes: size,
                    action_kind: "guide".to_string(),
                    command: Vec::new(),
                    guide: format!("运行 sudo apt remove {} 卸载该版本（需要管理员权限）。", name),
                    detail: format!("{} 可执行文件：{}", label, entry.path().to_string_lossy()),
                    open_path: String::new(),
                });
            }
            if !versions.is_empty() {
                groups.push(ToolchainGroup { toolchain: format!("{} 编译器", label), kind: "toolchain".to_string(), versions });
            }
        }
    }

    // --- 4. Rust toolchains via rustup --------------------------------------
    let home = PathBuf::from(default_scan_root());
    let rustup = home.join(".cargo").join("bin").join("rustup");
    if rustup.exists() {
        if let Ok(out) = crate::exec::run_capture(&[rustup.to_string_lossy().to_string(), "toolchain".into(), "list".into()], 10_000) {
            let mut versions = Vec::new();
            for line in out.lines() {
                let name = line.split_whitespace().next().unwrap_or("");
                let version = name.split('-').next().unwrap_or("");
                if version.is_empty() || !version.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                    continue;
                }
                let dir = home.join(".rustup").join("toolchains").join(name);
                let exists = dir.is_dir();
                let (_, bytes) = if exists { measure_dir(&dir, &never) } else { (0, 0) };
                versions.push(VersionEntry {
                    version: version.to_string(),
                    path: dir.to_string_lossy().to_string(),
                    bytes,
                    action_kind: "command".to_string(),
                    command: vec![rustup.to_string_lossy().to_string(), "toolchain".into(), "uninstall".into(), name.to_string()],
                    guide: "执行 rustup toolchain uninstall 卸载旧版工具链。".to_string(),
                    detail: format!("rustup 工具链：{}", name),
                    open_path: if exists { dir.to_string_lossy().to_string() } else { String::new() },
                });
            }
            if !versions.is_empty() {
                groups.push(ToolchainGroup { toolchain: "Rust 工具链".to_string(), kind: "toolchain".to_string(), versions });
            }
        }
    }

    groups
}

/// Lists real mounted filesystems using `df -B1 -P -T` (virtual/pseudo
/// filesystems and snap mounts are skipped).
pub fn list_drives() -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    let Ok(text) = crate::exec::run_capture(&["df".into(), "-B1".into(), "-P".into(), "-T".into()], 8_000) else {
        return out;
    };
    const SKIP_FS: &[&str] = &[
        "tmpfs", "devtmpfs", "squashfs", "overlay", "proc", "sysfs", "devpts", "cgroup", "cgroup2", "autofs",
        "ramfs", "pstore", "nsfs", "efivarfs", "debugfs", "tracefs", "securityfs", "fusectl", "binfmt_misc",
        "hugetlbfs", "mqueue", "rpc_pipefs", "selinuxfs", "configfs",
    ];
    const SKIP_MOUNT: &[&str] = &["/snap", "/proc", "/sys", "/dev", "/run", "/boot/efi"];
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 7 {
            continue;
        }
        let (fs_type, total_s, _used_s, free_s, mount) = (cols[1], cols[2], cols[3], cols[4], cols[6]);
        if SKIP_FS.contains(&fs_type) || SKIP_MOUNT.iter().any(|p| mount == *p || mount.starts_with(&format!("{}/", p))) {
            continue;
        }
        let (Ok(total), Ok(free)) = (total_s.parse::<u64>(), free_s.parse::<u64>()) else { continue };
        if total == 0 {
            continue;
        }
        let name = if mount == "/" { "/".to_string() } else { mount.trim_end_matches('/').rsplit('/').next().unwrap_or(mount).to_string() };
        let kind = if matches!(fs_type, "nfs" | "nfs4" | "cifs" | "smb3" | "fuse.sshfs") { "network" } else { "fixed" };
        out.push(serde_json::json!({
            "path": mount,
            "name": name,
            "label": "",
            "fs": fs_type,
            "kind": kind,
            "total": total,
            "free": free,
        }));
    }
    out
}

/// Launches the privileged helper via `pkexec`, waits for it and returns the
/// helper's result JSON text.
pub fn run_elevated_helper(plan_path: &Path, result_path: &Path, timeout_ms: u64) -> Result<String, String> {
    let helper = std::env::var_os("DEVCLEANER_HELPER")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("devcleaner_helper")))
                .filter(|p| p.exists())
        })
        .ok_or_else(|| "未找到 devcleaner_helper 可执行文件（请确认它与主程序位于同一目录）".to_string())?;

    let has_pkexec = crate::exec::run_capture(&["sh".into(), "-c".into(), "command -v pkexec".into()], 3_000).is_ok();
    if !has_pkexec {
        return Err("未找到 pkexec，请先安装 polkit：sudo apt install policykit-1".to_string());
    }
    let args = vec![
        "pkexec".to_string(),
        helper.to_string_lossy().to_string(),
        plan_path.to_string_lossy().to_string(),
        result_path.to_string_lossy().to_string(),
    ];
    let output = crate::exec::run_capture(&args, timeout_ms);
    let result_text = fs::read_to_string(result_path).map_err(|_| match output {
        Ok(_) => "提权 helper 未写入结果文件".to_string(),
        Err(err) => format!("提权执行失败：{}", err),
    })?;
    Ok(result_text)
}

/// Minimal UTC formatter (YYYY-MM-DDThh:mm:ss) without external crates.
fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Civil date from days since epoch (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", year, month, d, h, m, s)
}
