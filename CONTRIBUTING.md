# 贡献指南（Contributing to DevCleaner）

感谢愿意一起把 DevCleaner 做得更省心、更可信！无论是补充一条开发工具缓存规则，还是修复 Windows / Linux 的适配问题，都欢迎提 PR。

## 最快的方式：提交一条 15 行的缓存清理规则

规则位于 `rules/*.json`，由 Rust 引擎的 `rules` 模块加载，**不需要改任何代码**。每个规则文件对应一个工具：

```json
{
  "id": "uv",
  "name": "uv 缓存",
  "description": "uv 的 wheel 与源码构建缓存",
  "query": { "command": ["uv", "cache", "dir"] },
  "paths": ["%LOCALAPPDATA%/uv/cache", "~/.cache/uv"],
  "clean": { "command": ["uv", "cache", "clean"] },
  "note": "优先执行 uv cache clean"
}
```

字段说明：

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `id` | 是 | 唯一标识，小写字母/数字/连字符，与文件名保持一致 |
| `name` | 是 | 界面显示名称 |
| `description` | 否 | 一句话说明该缓存是什么 |
| `query` | 否 | 原生查询命令，取 stdout 最后一行为路径；失败时回退 `paths` |
| `paths` | 否 | 跨平台默认路径；支持 `~`、`%VAR%`、`$VAR` / `${VAR}` |
| `paths_windows` / `paths_linux` | 否 | 仅特定平台追加的路径 |
| `clean` | 否 | 工具自带的原生清理命令（如 `npm cache clean --force`）；缺失时界面走“移入回收站” |
| `note` | 否 | 清理前提醒用户的注意事项 |

提交规则前请自测：

```powershell
cargo run --release --manifest-path core/Cargo.toml --bin task_cli -- dev_cache '{"rules_dir":"D:/path/to/devcleaner/rules"}'
```

并确保：

1. 文件为 UTF-8 无 BOM 的合法 JSON，`cargo test --manifest-path core/Cargo.toml` 中的 `loads_repo_rules` 通过。
2. 只填写工具官方文档确认过的缓存目录；不要指向用户文档、项目源码或系统核心目录。
3. 如有原生清理命令，必须是非交互、无提示确认的（否则请省略 `clean`，让用户走回收站）。

## 安全红线（任何 PR 都必须遵守）

- 主程序（Flutter UI 与 Rust 引擎）**永远以普通用户权限运行**，系统级操作只能通过 `devcleaner_helper` + UAC / `pkexec`。
- 遍历、统计与查重必须跳过符号链接、目录联接 / 重解析点；硬链接不得当作重复文件删除。
- 引擎底层硬编码保护系统核心目录（`System32`、`SysWOW64`、`WinSxS`、`/usr/bin`、`/etc` 等），不得通过规则或参数绕过。
- 默认走系统回收站（Windows `SHFileOperationW` / Linux freedesktop Trash）。
- helper 只接受白名单动作；`pnputil /delete-driver` 不得添加 `/force`，不得引入任意命令执行入口。
- 所有清理与提权动作必须写入操作日志（`oplog`）。

## 开发环境

| 组件 | 要求 |
| --- | --- |
| Flutter | 3.50+，支持 Windows / Linux 桌面端 |
| Rust | stable（`cargo` / `rustc`） |
| Windows | Visual Studio 2022/2026，含“使用 C++ 的桌面开发” |
| Linux | `clang cmake ninja-build pkg-config libgtk-3-dev liblzma-dev` |

常用命令：

```powershell
# 引擎单元测试
cargo test --manifest-path core/Cargo.toml

# 单个任务的手动验证（打印 NDJSON 事件）
cargo run --release --manifest-path core/Cargo.toml --bin task_cli -- toolchains '{}'

# 前端静态检查与测试（含 FFI 端到端测试）
cd ui
flutter pub get
flutter analyze
flutter test

# 本地构建（会自动调用 cargo 并把 DLL / helper / rules 打进产物目录）
flutter build windows --release
```

## 代码约定

- Rust 模块位于 `core/src/`：每个清理模块实现 `CleanerTask` 并在 `Engine::new` 注册；新模块需要同时在 `ui/lib/core/engine_service.dart` 侧通过 task id 调用。
- Dart 页面位于 `ui/lib/pages/`，破坏性操作统一调用 `trash` / `run_command` / `privileged_helper` 任务，并在界面上让用户清楚看到将执行的命令或移入回收站的目标。
- 提交前请确保 `cargo test`、`flutter analyze`、`flutter test` 全部通过，并附上实际运行输出。
- 提交信息建议使用 `feat:` / `fix:` / `docs:` / `chore:` 前缀。

## 发布流程（维护者）

1. 更新 `ui/pubspec.yaml` 与 `core/Cargo.toml` 的版本号。
2. `git tag v0.1.0 && git push origin v0.1.0`。
3. `.github/workflows/release.yml` 会自动构建 Windows（Portable zip + Inno Setup 安装包）与 Ubuntu（`.deb` + `.AppImage`），生成 `SHA256SUMS.txt` 并发布到 GitHub Releases。

## 捐赠

DevCleaner 不会弹窗催捐，也不会锁功能。如果它帮你省出了不少空间，欢迎通过仓库顶部的 Sponsor 入口或爱发电支持后续开发；也欢迎直接提交规则 PR。
