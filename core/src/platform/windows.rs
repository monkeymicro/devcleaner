use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn normalize(path: &str) -> String {
    let mut s = path.replace('/', "\\").to_ascii_lowercase();
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    s
}

fn under(child: &str, parent: &str) -> bool {
    if child == parent {
        return true;
    }
    child.len() > parent.len()
        && child.starts_with(parent)
        && matches!(child.as_bytes()[parent.len()], b'\\' | b'/')
}

/// Hard-coded blacklist of core system directories that must never be touched.
pub fn protected_roots() -> Vec<String> {
    let mut roots = Vec::new();
    if let Some(sysroot) = env_path("SystemRoot") {
        for sub in ["System32", "SysWOW64", "WinSxS"] {
            roots.push(normalize(&sysroot.join(sub).to_string_lossy()));
        }
        roots.push(normalize(&sysroot.join("System32").join("config").to_string_lossy()));
    }
    if let Some(pf) = env_path("ProgramFiles") {
        roots.push(normalize(&pf.join("WindowsApps").to_string_lossy()));
    }
    roots
}

pub fn is_protected_path(path: &str) -> bool {
    if path.is_empty() {
        return true;
    }
    let norm = normalize(path);
    protected_roots().iter().any(|root| under(&norm, root))
}

/// Symlinks, junctions and any other reparse point are link-like and must not
/// be traversed or counted as duplicate candidates.
pub fn is_link_like(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(meta) => meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0,
        Err(_) => false,
    }
}

pub fn default_scan_root() -> String {
    env_path("USERPROFILE")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "C:\\Users".to_string())
}

pub fn is_system_protected_dir(path: &Path) -> bool {
    is_protected_path(&path.to_string_lossy())
}

/// OS / program directories skipped when walking an entire drive for
/// installers or duplicate files (avoids slow and noisy system trees).
pub fn is_scan_skip_dir(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(
        name.as_str(),
        "$recycle.bin"
            | "system volume information"
            | "windows"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "recovery"
            | "perflogs"
            | "config.msi"
            | "$windows.~bt"
            | "$windows.~ws"
            | "msocache"
            | "windowsapps"
    ) || name.starts_with('$')
}

pub fn default_installer_dirs() -> Vec<String> {
    let Some(home) = env_path("USERPROFILE") else { return Vec::new() };
    vec![
        home.join("Downloads").to_string_lossy().to_string(),
        home.join("Desktop").to_string_lossy().to_string(),
    ]
}

pub fn default_duplicate_dirs() -> Vec<String> {
    let Some(home) = env_path("USERPROFILE") else { return Vec::new() };
    ["Documents", "Downloads", "Pictures", "Desktop"]
        .iter()
        .map(|d| home.join(d).to_string_lossy().to_string())
        .collect()
}

/// Directory for local engine caches (hash SQLite database, logs).
pub fn cache_dir() -> PathBuf {
    env_path("LOCALAPPDATA")
        .map(|p| p.join("DevCleaner"))
        .unwrap_or_else(|| std::env::temp_dir().join("DevCleaner"))
}

/// Hide the console window when spawning CLI tools from a GUI app.
pub fn apply_no_window(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

// ---------------------------------------------------------------------------
// Phase 3 platform collectors
// ---------------------------------------------------------------------------

/// Runs a command line through cmd with UTF-8 console output so Chinese
/// display names survive piping. Uses `raw_arg` because cmd does not
/// understand the `\"` escaping that Rust's normal argument quoting applies.
pub fn run_shell_utf8(command_line: &str, timeout_ms: u64) -> Result<String, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    let mut cmd = Command::new("cmd");
    cmd.arg("/D").arg("/C").raw_arg(format!("chcp 65001>nul & {}", command_line));
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    apply_no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("无法启动 cmd：{}", e))?;

    // Drain both pipes concurrently: `reg query` can emit far more than the
    // Windows pipe buffer size, which would deadlock a wait-then-read flow.
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() > std::time::Duration::from_millis(timeout_ms) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err("命令执行超时".to_string());
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = out_thread.join();
                let _ = err_thread.join();
                return Err(format!("等待命令失败：{}", e));
            }
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    if status.success() {
        Ok(String::from_utf8_lossy(&stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&stderr).to_string())
    }
}

/// Runs a native console tool and decodes its output with the OEM code page
/// (pnputil emits localized class names in that code page even inside cmd).
fn run_capture_oem(program: &str, args: &[&str], timeout_ms: u64) -> Result<String, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    #[link(name = "kernel32")]
    extern "system" {
        fn MultiByteToWideChar(cp: u32, flags: u32, src: *const u8, src_len: i32, dst: *mut u16, dst_len: i32) -> i32;
    }

    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    apply_no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("无法启动 {}：{}", program, e))?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() > Duration::from_millis(timeout_ms) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err("命令执行超时".to_string());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = out_thread.join();
                let _ = err_thread.join();
                return Err(format!("等待命令失败：{}", e));
            }
        }
    };
    let raw = out_thread.join().unwrap_or_default();
    let _ = err_thread.join();
    if !status.success() {
        return Err(format!("{} 退出码 {:?}", program, status.code()));
    }
    // CP_OEMCP = 1
    let needed = unsafe { MultiByteToWideChar(1, 0, raw.as_ptr(), raw.len() as i32, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return Ok(String::from_utf8_lossy(&raw).to_string());
    }
    let mut wide = vec![0u16; needed as usize];
    let written = unsafe { MultiByteToWideChar(1, 0, raw.as_ptr(), raw.len() as i32, wide.as_mut_ptr(), needed) };
    wide.truncate(written.max(0) as usize);
    Ok(String::from_utf16_lossy(&wide))
}

fn reg_query_values(key: &str, value: &str) -> Vec<String> {
    let line = format!("reg query \"{}\" /s /v {}", key, value);
    let Ok(out) = run_shell_utf8(&line, 20_000) else { return Vec::new() };
    let mut values = Vec::new();
    for raw in out.lines() {
        let t = raw.trim();
        if let Some(rest) = t.strip_prefix(value) {
            let rest = rest.trim_start();
            let rest = rest
                .strip_prefix("REG_SZ")
                .or_else(|| rest.strip_prefix("REG_EXPAND_SZ"))
                .or_else(|| rest.strip_prefix("REG_MULTI_SZ"));
            if let Some(val) = rest {
                let v = val.trim();
                if !v.is_empty() {
                    values.push(v.to_string());
                }
            }
        }
    }
    values
}

pub fn collect_installed_apps() -> Vec<String> {
    const KEYS: &[&str] = &[
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKCU\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ];
    let mut names = Vec::new();
    for key in KEYS {
        names.extend(reg_query_values(key, "DisplayName"));
    }
    names.sort();
    names.dedup();
    names
}

pub fn orphan_roots() -> Vec<String> {
    ["APPDATA", "LOCALAPPDATA", "PROGRAMDATA"]
        .iter()
        .filter_map(|k| env_path(k))
        .map(|p| p.to_string_lossy().to_string())
        .collect()
}

/// Generic / OS-owned folders that must never be flagged as orphan residue.
pub fn orphan_skip_names() -> &'static [&'static str] {
    &[
        "microsoft",
        "packages",
        "temp",
        "crashdumps",
        "connecteddevicesplatform",
        "comms",
        "nvidia",
        "intel",
        "programs",
        "package cache",
        "usoprivate",
        "usoshared",
        "publishers",
        "adobe",
        "placeholdertilelogfolder",
        "pkgcache",
        "virtualbox",
    ]
}

fn parse_pnputil_drivers(text: &str) -> Vec<DriverRecord> {
    let mut records = Vec::new();
    let mut current = DriverRecord::default();
    let field = |line: &str, label: &str| line.strip_prefix(label).map(|s| s.trim().to_string());
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            if !current.published.is_empty() {
                records.push(std::mem::take(&mut current));
            }
            continue;
        }
        if let Some(v) = field(line, "Published Name:") {
            current.published = v;
        } else if let Some(v) = field(line, "Original Name:") {
            current.original = v;
        } else if let Some(v) = field(line, "Provider Name:") {
            current.provider = v;
        } else if let Some(v) = field(line, "Class Name:") {
            current.class = v;
        } else if let Some(v) = field(line, "Driver Version:") {
            current.version = v;
        }
    }
    if !current.published.is_empty() {
        records.push(current);
    }
    records
}

#[derive(Default)]
struct DriverRecord {
    published: String,
    original: String,
    provider: String,
    class: String,
    version: String,
}

pub fn collect_toolchain_groups() -> Vec<crate::toolchains::ToolchainGroup> {
    use crate::dev_cache::measure_dir;
    use crate::toolchains::{ToolchainGroup, VersionEntry};
    let never = std::sync::atomic::AtomicBool::new(false);
    let mut groups: Vec<ToolchainGroup> = Vec::new();

    // --- 1. Driver packages via pnputil /enum-drivers -----------------------
    if let Ok(out) = run_capture_oem("pnputil", &["/enum-drivers"], 20_000) {
        let records = parse_pnputil_drivers(&out);
        // Index DriverStore\FileRepository folders by "<original name>" prefix.
        let mut store_dirs: Vec<(String, PathBuf)> = Vec::new();
        if let Some(sysroot) = env_path("SystemRoot") {
            let repo = sysroot.join("System32").join("DriverStore").join("FileRepository");
            if let Ok(rd) = fs::read_dir(&repo) {
                for entry in rd.flatten() {
                    if let Ok(ft) = entry.file_type() {
                        if ft.is_dir() {
                            let folder = entry.file_name().to_string_lossy().to_lowercase();
                            if let Some(idx) = folder.find(".inf") {
                                store_dirs.push((folder[..idx + 4].to_string(), entry.path()));
                            }
                        }
                    }
                }
            }
        }

        let mut by_original: std::collections::BTreeMap<String, Vec<DriverRecord>> = Default::default();
        for rec in records {
            by_original.entry(rec.original.to_lowercase()).or_default().push(rec);
        }
        for (original, recs) in by_original {
            if recs.is_empty() {
                continue;
            }
            let multi = recs.len() > 1;
            let mut versions = Vec::new();
            for rec in recs {
                let mut bytes = 0u64;
                if multi {
                    for (key, dir) in &store_dirs {
                        if *key == original {
                            let (_, b) = measure_dir(dir, &never);
                            bytes += b;
                        }
                    }
                }
                versions.push(VersionEntry {
                    version: rec.version.clone(),
                    path: if rec.published.is_empty() { original.clone() } else { rec.published.clone() },
                    bytes,
                    action_kind: "driver_delete".to_string(),
                    command: vec!["pnputil".into(), "/delete-driver".into(), rec.published.clone()],
                    guide: "需要管理员权限：在“以管理员身份运行”的终端执行该命令，或由提权 helper 执行（不加 /force）。".to_string(),
                    detail: format!("原始 INF：{} · 提供商：{} · 类别：{}", rec.original, rec.provider, rec.class),
                    open_path: String::new(),
                });
            }
            groups.push(ToolchainGroup {
                toolchain: format!("驱动包 · {}", original),
                kind: "driver".to_string(),
                versions,
            });
        }
    }

    // --- 2. MSVC toolchains via vswhere -------------------------------------
    let mut vs_installs: Vec<PathBuf> = Vec::new();
    let vswhere = env_path("ProgramFiles(x86)")
        .map(|p| p.join("Microsoft Visual Studio").join("Installer").join("vswhere.exe"));
    if let Some(vswhere) = vswhere.filter(|p| p.exists()) {
        let line = format!(
            "\"{}\" -all -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath",
            vswhere.to_string_lossy()
        );
        if let Ok(out) = run_shell_utf8(&line, 15_000) {
            for l in out.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
                vs_installs.push(PathBuf::from(l));
            }
        }
    }
    // The Visual Studio Installer executable lives in the shared Installer
    // directory on current Visual Studio releases (not under Common7\IDE).
    let vs_installer_exe = [
        env_path("ProgramFiles(x86)").map(|p| p.join("Microsoft Visual Studio").join("Installer").join("vs_installer.exe")),
        env_path("ProgramFiles").map(|p| p.join("Microsoft Visual Studio").join("Installer").join("vs_installer.exe")),
        vs_installs.first().map(|i| i.join("Common7").join("IDE").join("vs_installer.exe")),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_file());

    let mut msvc_versions = Vec::new();
    for install in &vs_installs {
        let msvc_root = install.join("VC").join("Tools").join("MSVC");
        let Ok(rd) = fs::read_dir(&msvc_root) else { continue };
        for entry in rd.flatten() {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let ver = entry.file_name().to_string_lossy().to_string();
            let (_, bytes) = measure_dir(&entry.path(), &never);
            let open_path = if let Some(exe) = &vs_installer_exe {
                exe.to_string_lossy().to_string()
            } else if install.is_dir() {
                install.to_string_lossy().to_string()
            } else {
                String::new()
            };
            msvc_versions.push(VersionEntry {
                version: ver,
                path: entry.path().to_string_lossy().to_string(),
                bytes,
                action_kind: "guide".to_string(),
                command: Vec::new(),
                guide: "不做静默删除：点击下方链接打开 Visual Studio Installer（或 Visual Studio 安装目录）→ 修改 → 单个组件，取消勾选旧版 MSVC 生成工具。".to_string(),
                detail: format!("Visual Studio 安装：{}", install.to_string_lossy()),
                open_path,
            });
        }
    }
    if !msvc_versions.is_empty() {
        groups.push(ToolchainGroup { toolchain: "MSVC 生成工具".to_string(), kind: "toolchain".to_string(), versions: msvc_versions });
    }

    // --- 3. Windows SDK versions -------------------------------------------
    if let Some(pf86) = env_path("ProgramFiles(x86)") {
        let include_root = pf86.join("Windows Kits").join("10").join("Include");
        if let Ok(rd) = fs::read_dir(&include_root) {
            let mut versions = Vec::new();
            for entry in rd.flatten() {
                if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    continue;
                }
                let ver = entry.file_name().to_string_lossy().to_string();
                if !ver.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                    continue;
                }
                let (_, bytes) = measure_dir(&entry.path(), &never);
                versions.push(VersionEntry {
                    version: ver,
                    path: entry.path().to_string_lossy().to_string(),
                    bytes,
                    action_kind: "guide".to_string(),
                    command: Vec::new(),
                    guide: "不做强制静默删除：在 Visual Studio Installer 的单个组件中移除旧版 Windows SDK，或在“设置 → 应用”中卸载。".to_string(),
                    detail: format!("体积仅统计 Include 目录：{}", entry.path().to_string_lossy()),
                    open_path: entry.path().to_string_lossy().to_string(),
                });
            }
            if !versions.is_empty() {
                groups.push(ToolchainGroup { toolchain: "Windows SDK".to_string(), kind: "toolchain".to_string(), versions });
            }
        }
    }

    // --- 4. CUDA Toolkits ---------------------------------------------------
    if let Some(pf) = env_path("ProgramFiles") {
        let cuda_root = pf.join("NVIDIA GPU Computing Toolkit").join("CUDA");
        if let Ok(rd) = fs::read_dir(&cuda_root) {
            let mut versions = Vec::new();
            for entry in rd.flatten() {
                if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    continue;
                }
                let raw_name = entry.file_name().to_string_lossy().to_string();
                let ver = raw_name.trim_start_matches(['v', 'V']).to_string();
                if ver.is_empty() || !ver.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                    continue;
                }
                let (_, bytes) = measure_dir(&entry.path(), &never);
                // Some CUDA installers ship uninstall*.exe in the install dir;
                // otherwise expose the install directory itself.
                let uninstaller = fs::read_dir(&entry.path()).ok().and_then(|rd| {
                    rd.flatten().find_map(|e| {
                        let name = e.file_name().to_string_lossy().to_lowercase();
                        if name.starts_with("uninstall") && name.ends_with(".exe") && e.path().is_file() {
                            Some(e.path())
                        } else {
                            None
                        }
                    })
                });
                let open_path = uninstaller
                    .clone()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| entry.path().to_string_lossy().to_string());
                let guide = if uninstaller.is_some() {
                    format!("不做强制静默删除：点击下方链接打开 CUDA 卸载程序，或通过 设置 → 应用 卸载 CUDA Toolkit {}。", raw_name)
                } else {
                    format!(
                        "不做强制静默删除：通过 设置 → 应用 卸载 CUDA Toolkit {}；点击下方链接可打开安装目录查看组件。",
                        raw_name
                    )
                };
                versions.push(VersionEntry {
                    version: ver,
                    path: entry.path().to_string_lossy().to_string(),
                    bytes,
                    action_kind: "guide".to_string(),
                    command: Vec::new(),
                    guide,
                    detail: format!("CUDA Toolkit 安装目录：{}", entry.path().to_string_lossy()),
                    open_path,
                });
            }
            if !versions.is_empty() {
                groups.push(ToolchainGroup { toolchain: "CUDA Toolkit".to_string(), kind: "toolchain".to_string(), versions });
            }
        }
    }

    // --- 5. Rust toolchains via rustup --------------------------------------
    if let Some(home) = env_path("USERPROFILE") {
        let rustup = home.join(".cargo").join("bin").join("rustup.exe");
        if rustup.exists() {
            if let Ok(out) = crate::exec::run_capture(&[rustup.to_string_lossy().to_string(), "toolchain".into(), "list".into()], 10_000) {
                let mut versions = Vec::new();
                for line in out.lines() {
                    let name = line.split_whitespace().next().unwrap_or("");
                    let version = name.split('-').next().unwrap_or("");
                    if version.is_empty() || !version.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        continue; // stable / nightly / beta channels are not aged out here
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
    }

    groups
}

// ---------------------------------------------------------------------------
// Disk / drive enumeration
// ---------------------------------------------------------------------------

#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalDriveStringsW(buffer_length: u32, buffer: *mut u16) -> u32;
    fn GetDriveTypeW(root_path: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(
        directory_name: *const u16,
        free_bytes_available: *mut u64,
        total_bytes: *mut u64,
        total_free_bytes: *mut u64,
    ) -> i32;
    fn GetVolumeInformationW(
        root_path: *const u16,
        volume_name: *mut u16,
        volume_name_size: u32,
        serial: *mut u32,
        max_component_len: *mut u32,
        fs_flags: *mut u32,
        fs_name: *mut u16,
        fs_name_size: u32,
    ) -> i32;
}

/// Lists mounted Windows drives (fixed, removable, network; CD-ROM/RAM disks
/// are skipped) with total/free capacity and volume label.
pub fn list_drives() -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    let needed = unsafe { GetLogicalDriveStringsW(0, std::ptr::null_mut()) };
    if needed == 0 {
        return out;
    }
    let mut buffer = vec![0u16; needed as usize + 1];
    let written = unsafe { GetLogicalDriveStringsW(buffer.len() as u32, buffer.as_mut_ptr()) };
    if written == 0 {
        return out;
    }
    let mut roots: Vec<String> = Vec::new();
    let mut current = String::new();
    for &unit in &buffer[..written as usize] {
        if unit == 254 {
            break;
        }
        if unit == 0 {
            if !current.is_empty() {
                roots.push(std::mem::take(&mut current));
            }
        } else if let Some(ch) = char::from_u32(unit as u32) {
            current.push(ch);
        }
    }

    for root in roots {
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let drive_type = unsafe { GetDriveTypeW(wide.as_ptr()) };
        let kind = match drive_type {
            2 => "removable",
            3 => "fixed",
            4 => "network",
            5 | 6 => continue, // CD-ROM / RAM disk
            _ => "other",
        };
        let mut free_to_caller: u64 = 0;
        let mut total: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free_to_caller, &mut total, &mut total_free) };
        if ok == 0 || total == 0 {
            continue;
        }
        let mut label_buf = vec![0u16; 261];
        let mut fs_buf = vec![0u16; 64];
        let label_ok = unsafe {
            GetVolumeInformationW(
                wide.as_ptr(),
                label_buf.as_mut_ptr(),
                label_buf.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_buf.as_mut_ptr(),
                fs_buf.len() as u32,
            )
        };
        let label = if label_ok != 0 {
            let end = label_buf.iter().position(|&c| c == 0).unwrap_or(label_buf.len());
            String::from_utf16_lossy(&label_buf[..end])
        } else {
            String::new()
        };
        let fs = if label_ok != 0 {
            let end = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
            String::from_utf16_lossy(&fs_buf[..end])
        } else {
            String::new()
        };
        let name = root.trim_end_matches(['\\', '/']).to_string();
        out.push(serde_json::json!({
            "path": root,
            "name": name,
            "label": label,
            "fs": fs,
            "kind": kind,
            "total": total,
            "free": total_free,
        }));
    }
    out.sort_by(|a, b| a["path"].as_str().unwrap_or("").cmp(b["path"].as_str().unwrap_or("")));
    out
}

// ---------------------------------------------------------------------------
// Phase 4: elevated helper launcher
// ---------------------------------------------------------------------------

#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: *mut std::ffi::c_void,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: *mut std::ffi::c_void,
    lp_id_list: *mut std::ffi::c_void,
    lp_class: *const u16,
    hkey_class: *mut std::ffi::c_void,
    dw_hot_key: u32,
    h_icon: *mut std::ffi::c_void,
    h_process: *mut std::ffi::c_void,
}

#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
    fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn GetLastError() -> u32;
}

/// Launches the privileged helper via UAC (`ShellExecuteExW("runas")`), waits
/// for it to finish and returns the helper's result JSON text.
pub fn run_elevated_helper(plan_path: &Path, result_path: &Path, timeout_ms: u64) -> Result<String, String> {
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
    }

    let helper = std::env::var_os("DEVCLEANER_HELPER")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("devcleaner_helper.exe")))
                .filter(|p| p.exists())
        })
        .ok_or_else(|| "未找到 devcleaner_helper.exe（请确认它与主程序位于同一目录）".to_string())?;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = helper.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let params_text = format!("\"{}\" \"{}\"", plan_path.to_string_lossy(), result_path.to_string_lossy());
    let params: Vec<u16> = params_text.encode_utf16().chain(std::iter::once(0)).collect();

    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
    const SW_HIDE: i32 = 0;

    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        hwnd: std::ptr::null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: params.as_ptr(),
        lp_directory: std::ptr::null(),
        n_show: SW_HIDE,
        h_inst_app: std::ptr::null_mut(),
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        dw_hot_key: 0,
        h_icon: std::ptr::null_mut(),
        h_process: std::ptr::null_mut(),
    };

    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        // 1223 = ERROR_CANCELLED (user declined UAC).
        let hint = if code == 1223 { "用户取消了 UAC 授权" } else { "无法启动提权 helper" };
        return Err(format!("{}（错误码 {}）", hint, code));
    }
    let handle: *mut c_void = info.h_process;
    if handle.is_null() {
        return Err("提权 helper 未返回进程句柄".to_string());
    }
    let started = Instant::now();
    let wait_result;
    loop {
        let remaining = timeout_ms.saturating_sub(started.elapsed().as_millis() as u64);
        if remaining == 0 {
            wait_result = 0x102; // WAIT_TIMEOUT
            break;
        }
        let step = remaining.min(200) as u32;
        let r = unsafe { WaitForSingleObject(handle, step) };
        if r != 0x102 {
            wait_result = r;
            break;
        }
        if started.elapsed() > Duration::from_millis(timeout_ms) {
            wait_result = 0x102;
            break;
        }
    }
    let mut exit_code: u32 = 1;
    unsafe {
        GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);
    }
    if wait_result == 0x102 {
        return Err("提权 helper 执行超时".to_string());
    }
    match fs::read_to_string(result_path) {
        Ok(text) => Ok(text),
        Err(_) => Err(format!("提权 helper 未写入结果文件（退出码 {}）", exit_code)),
    }
}

#[repr(C)]
struct ShFileOpStructW {
    hwnd: *mut std::ffi::c_void,
    w_func: u32,
    p_from: *const u16,
    p_to: *const u16,
    f_flags: u16,
    f_any_operations_aborted: i32,
    h_name_mappings: *mut std::ffi::c_void,
    lpsz_progress_title: *const u16,
}

#[link(name = "shell32")]
extern "system" {
    fn SHFileOperationW(op: *mut ShFileOpStructW) -> i32;
}

/// Moves a file or directory to the Windows Recycle Bin (native, undoable).
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    const FO_DELETE: u32 = 0x0003;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    let abs = std::fs::canonicalize(path).map_err(|e| format!("无法定位路径：{}", e))?;
    let text = abs.to_string_lossy();
    // Strip the \\?\ verbatim prefix; shell APIs expect a regular path.
    let cleaned = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut wide: Vec<u16> = cleaned.encode_utf16().collect();
    wide.push(0);
    wide.push(0); // double-null terminated list

    let mut op = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: wide.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code == 0 && op.f_any_operations_aborted == 0 {
        Ok(())
    } else {
        Err(format!("移入回收站失败（错误码 0x{:X}）", code))
    }
}
