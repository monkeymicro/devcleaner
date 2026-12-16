//! Community-maintained JSON rule loader for developer package caches.
//!
//! Rule schema (rules/*.json):
//! {
//!   "id": "uv",
//!   "name": "uv 缓存",
//!   "description": "...",
//!   "query": { "command": ["uv", "cache", "dir"] },        // optional
//!   "paths": ["%LOCALAPPDATA%\\uv\\cache", "~/.cache/uv"], // fallback paths
//!   "paths_windows": [...], "paths_linux": [...],           // optional extras
//!   "clean": { "command": ["uv", "cache", "clean"] },       // optional native clean
//!   "note": "..."
//! }

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleCommand {
    pub command: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub query: Option<RuleCommand>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub paths_windows: Vec<String>,
    #[serde(default)]
    pub paths_linux: Vec<String>,
    #[serde(default)]
    pub clean: Option<RuleCommand>,
}

impl Rule {
    /// All fallback paths applicable to the current platform, in order.
    pub fn platform_paths(&self) -> Vec<String> {
        let mut out = self.paths.clone();
        if cfg!(windows) {
            out.extend(self.paths_windows.iter().cloned());
        } else {
            out.extend(self.paths_linux.iter().cloned());
        }
        out
    }
}

/// Loads every `*.json` rule file in `dir`, sorted by id for stable output.
pub fn load_rules(dir: &Path) -> Result<Vec<Rule>, String> {
    if !dir.is_dir() {
        return Err(format!("规则目录不存在：{}", dir.display()));
    }
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("无法读取规则目录：{} ({})", dir.display(), e))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("json")).unwrap_or(false))
        .collect();
    files.sort();

    let mut rules = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file)
            .map_err(|e| format!("无法读取规则文件 {}：{}", file.display(), e))?;
        let rule: Rule = serde_json::from_str(&text)
            .map_err(|e| format!("规则文件 {} 解析失败：{}", file.display(), e))?;
        if rule.id.trim().is_empty() {
            return Err(format!("规则文件 {} 缺少 id", file.display()));
        }
        rules.push(rule);
    }
    rules.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(rules)
}

/// Expands `~`, `%VAR%` and `$VAR` / `${VAR}` placeholders.
pub fn expand_path(template: &str) -> PathBuf {
    let mut s = template.trim().to_string();
    if s.is_empty() {
        return PathBuf::new();
    }
    if s == "~" {
        s = home_dir().to_string_lossy().to_string();
    } else if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        s = format!("{}{}{}", home_dir().to_string_lossy(), std::path::MAIN_SEPARATOR, rest);
    }

    // %VAR% (Windows style)
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '%') {
                let name: String = chars[i + 1..i + 1 + end].iter().collect();
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    if let Some(val) = std::env::var_os(&name) {
                        out.push_str(&val.to_string_lossy());
                        i = i + end + 2;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    // $VAR / ${VAR} (POSIX style)
    let mut final_s = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            if chars[i + 1] == '{' {
                if let Some(end) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let name: String = chars[i + 2..i + 2 + end].iter().collect();
                    if let Some(val) = std::env::var_os(&name) {
                        final_s.push_str(&val.to_string_lossy());
                        i = i + end + 3;
                        continue;
                    }
                }
            } else {
                let mut j = i + 1;
                while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                    j += 1;
                }
                if j > i + 1 {
                    let name: String = chars[i + 1..j].iter().collect();
                    if let Some(val) = std::env::var_os(&name) {
                        final_s.push_str(&val.to_string_lossy());
                        i = j;
                        continue;
                    }
                }
            }
        }
        final_s.push(chars[i]);
        i += 1;
    }

    #[cfg(windows)]
    let final_s = final_s.replace('/', "\\");
    PathBuf::from(final_s)
}

pub fn home_dir() -> PathBuf {
    crate::platform::default_scan_root().into()
}

#[cfg(windows)]
fn normalize_scope(s: &str) -> String {
    let mut t = s.replace('/', "\\").to_ascii_lowercase();
    while t.len() > 3 && t.ends_with('\\') {
        t.pop();
    }
    t
}

#[cfg(not(windows))]
fn normalize_scope(s: &str) -> String {
    let mut t = s.to_string();
    while t.len() > 1 && t.ends_with('/') {
        t.pop();
    }
    t
}

/// True when `path` lies on the selected disk / mount point. `None` means no
/// disk restriction (all paths in scope).
pub fn path_in_scope(path: &Path, disk_root: Option<&str>) -> bool {
    let Some(root) = disk_root.map(|r| r.trim()).filter(|r| !r.is_empty()) else {
        return true;
    };
    let r = normalize_scope(root);
    let p = normalize_scope(&path.to_string_lossy());
    if r.is_empty() || r == "/" {
        return true;
    }
    #[cfg(windows)]
    {
        if r.len() == 3 && r.ends_with('\\') {
            // Drive root like "d:\": every path on that drive matches.
            return p.starts_with(&r);
        }
        p == r || p.starts_with(&format!("{}\\", r))
    }
    #[cfg(not(windows))]
    {
        p == r || p.starts_with(&format!("{}/", r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_handles_tilde_and_env() {
        std::env::set_var("DEVCLEANER_RULE_TEST", "abc");
        let p = expand_path("$DEVCLEANER_RULE_TEST/sub");
        assert_eq!(p, PathBuf::from("abc/sub"));
        let p2 = expand_path("%DEVCLEANER_RULE_TEST%/x");
        assert_eq!(p2, PathBuf::from("abc/x"));
        let p3 = expand_path("~/cache");
        assert!(p3.to_string_lossy().ends_with("cache"));
        assert!(!p3.to_string_lossy().starts_with('~'));
    }

    #[test]
    fn loads_repo_rules() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("rules");
        let rules = load_rules(&dir).expect("rules load");
        assert!(rules.len() >= 6, "expected shipped rules, got {}", rules.len());
        assert!(rules.iter().any(|r| r.id == "uv"));
        assert!(rules.iter().any(|r| r.id == "pip"));
        assert!(rules.iter().any(|r| r.id == "cargo"));
    }
}
