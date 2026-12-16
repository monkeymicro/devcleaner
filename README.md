# DevCleaner

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-2f6f6b.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/monkeymicro/devcleaner?display_name=tag&sort=semver)](https://github.com/monkeymicro/devcleaner/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-2f6f6b.svg)](#)
[![Sponsor](https://img.shields.io/badge/Sponsor-%E2%9D%A4-db61a2.svg)](#赞助与支持)

面向程序员的跨平台桌面清理工具：**Flutter 桌面 UI（Windows / Linux）+ Rust 核心引擎（`cdylib` + `dart:ffi`）**。
界面、扫描规则库和系统提权操作彼此解耦，主程序始终以普通用户权限运行，系统级清理只通过独立 helper（UAC / `pkexec`）按需提权执行。

![DevCleaner 10 秒演示](docs/demo.gif)

> 上图是 10 秒示意动图（由 `docs/make_demo_gif.py` 生成，非真实录屏）。发布前建议用 ScreenToGif / Peek 录制 10 秒真实操作替换 `docs/demo.gif`：先展示本机扫出 `uv + conda + 旧版 MSVC + 重复安装包` 共约 45 GB，再演示 Dry-Run 预演与一键移入回收站。

**为什么安全**：界面里会明确展示将执行什么命令（或移入回收站）、命中了哪条 `rules/*.json` 规则，清理默认移入系统回收站并记录完整操作日志；系统核心目录与符号链接在引擎底层写死跳过。

## 赞助与支持

DevCleaner 是 Apache-2.0 协议的免费开源项目，不弹窗催捐、不锁任何功能。如果它帮你省出了几十 GB 磁盘空间，欢迎通过以下方式支持后续开发（仓库顶部有 Sponsor 按钮）：

应用内左下角「支持项目」弹窗提供可点击的 GitHub 图标按钮，点击会直接在浏览器打开仓库：

![支持项目弹窗](docs/screenshots/04-support-dialog.png)


- GitHub Sponsors / Ko-fi / Buy Me a Coffee（见 [`.github/FUNDING.yml`](.github/FUNDING.yml)）
- 国内：爱发电 / 微信赞赏码页面（同上配置）
- 零成本支持：点一个 Star、提交一条 15 行的 `rules/*.json` 规则 PR（见 [CONTRIBUTING.md](CONTRIBUTING.md)）

## 使用方法（面向使用者）

### 1. 下载与安装

从 [Releases](https://github.com/monkeymicro/devcleaner/releases) 选择对应平台产物（每个版本附带 `SHA256SUMS.txt` 供校验）：

| 平台 | 产物 | 使用方式 |
| --- | --- | --- |
| Windows | `DevCleaner-<版本>-windows-x64-portable.zip` | 解压到任意目录，双击 `DevCleaner/devcleaner_ui.exe` 即可，绿色免安装 |
| Windows | `DevCleaner-<版本>-windows-x64.msi` | 双击（或 `msiexec /i DevCleaner-*.msi`）安装；按当前用户安装到 `%LOCALAPPDATA%\Programs\DevCleaner`，无需管理员权限，创建开始菜单快捷方式，可在“设置 → 应用”中卸载 |
| Windows | `DevCleaner-<版本>-windows-x64-setup.exe` | Inno Setup 安装包，双击安装（同样按当前用户安装，无需管理员权限），带桌面快捷方式与卸载入口 |
| Ubuntu / Debian | `DevCleaner-<版本>-linux-amd64.deb` | `sudo apt install ./DevCleaner-<版本>-linux-amd64.deb`，之后在应用菜单或终端运行 `devcleaner` |
| Ubuntu / Debian | `DevCleaner-<版本>-linux-x86_64.AppImage` | `chmod +x` 后直接双击或运行，免安装 |

要求：Windows 10/11 x64，或 Ubuntu 22.04+ 桌面环境（需要 GTK3）。

### 2. 四步上手

1. **查看磁盘并选模块扫描**：首页「磁盘选择」展示本机各磁盘 / 分区的已用、可用与总计容量，并提供用户使用指引；左侧依次是 磁盘选择 / 开发包缓存 / 历史安装包 / 重复文件 / 卸载残留 / 编译链与驱动 / 操作日志。每个模块点右上角「扫描…」按钮，等待结果列表出现；多个模块可同时扫描。开发包缓存 / 历史安装包 / 重复文件只扫描首页当前选中的磁盘，切换磁盘后需重新扫描。
2. **勾选要清理的项**：页面底部会实时汇总“已选择 N 项，预计释放 X GB”。重复文件默认每组保留第一个文件；卸载残留默认不勾选，请逐个确认。
3. **执行清理**：确认无误后点「移入回收站」或「原生清理」。文件会进入系统回收站，误删可从回收站还原；有原生清理命令的工具（uv / pip / conda / npm）会执行工具官方清理命令。
4. **查看记录**：每次清理都会写入「操作日志」，默认位于 `%LOCALAPPDATA%\DevCleaner\logs\operations.log`（Linux 为 `~/.cache/devcleaner/logs/operations.log`）。

### 3. 各模块能做什么

| 模块 | 作用 | 安全设计 |
| --- | --- | --- |
| 磁盘选择 | 首页展示本机磁盘 / 分区的已用、可用、总计与使用率（Windows 原生 API / Linux `df`），附四步用户使用指引与安全说明 | 只读；点「刷新磁盘信息」可重新枚举 |
| 开发包缓存 | 按 `rules/*.json` 检测 uv、pip、conda、npm、cargo、HuggingFace、Ollama、Gradle、Playwright 缓存；只统计位于所选磁盘的缓存，位于其他磁盘的会标注“在其他磁盘” | 优先调用工具原生查询/清理命令；缺失时回退默认路径并移入回收站 |
| 历史安装包 | 递归扫描所选磁盘，找超过 30 天的 `.exe/.msi/.deb/.AppImage/.tar.gz` 等安装包（跳过 Windows / Program Files 等系统目录） | 后缀 + 文件魔数双重校验，天数可选 7/30/90/180 |
| 重复文件 | 递归扫描所选磁盘，文档与图片三级漏斗 BLAKE3 查重（大小 → 头尾 4KB → 全量），二次扫描命中 SQLite 哈希缓存 | 默认每组保留第一个；默认移入回收站 |
| 卸载残留 | 系统级检测（不受磁盘选择影响）：对照已安装软件白名单，找长期未写入且无进程占用的配置目录 | 结果仅为“疑似”，默认不勾选，需手动确认 |
| 编译链与驱动 | 系统级检测（不受磁盘选择影响）：多版本 MSVC / Windows SDK / CUDA / rustup / 旧驱动（Linux：旧内核、CUDA、gcc/clang） | 只标记同系列存在新版本的旧版，只给卸载命令/引导与可点击打开的真实路径，不静默删除 |
| 操作日志 | 查看清理与提权执行的完整记录 | JSON Lines 格式 |

### 4. 权限与安全

- 主程序**始终以普通用户身份运行**，不会弹 UAC 要求管理员权限。
- 只有当你主动点击旧驱动的「管理员执行清理」时，才会拉起独立的小工具 `devcleaner_helper`（Windows 弹 UAC / Linux 走 `pkexec`），它只执行白名单内的动作且不会带 `/force` 参数。
- 系统核心目录（`System32`、`SysWOW64`、`WinSxS`、`/usr/bin`、`/etc` 等）在引擎底层写死禁止触碰。
- 本机哈希缓存与日志都在 `%LOCALAPPDATA%\DevCleaner\`（Linux `~/.cache/devcleaner/`），删除该目录即可重置。

### 5. 常见问题

- **为什么有些目录被标成“疑似残留”？** 它只是没命中注册表 / dpkg 的软件白名单、无进程占用且 30 天未写入，可能是绿色软件配置或已卸载软件的残留，请确认后再清。
- **清理后能恢复吗？** 通过「移入回收站 / 原生清理回退路径」删除的内容会进入系统回收站，可从回收站还原；`uv cache clean`、`npm cache clean` 等是工具官方清理命令，清理的是缓存，程序会按需重新下载。
- **想支持新的开发工具缓存？** 在 `rules/` 下加一个 15 行的 JSON 文件即可，无需改代码，规范见 [CONTRIBUTING.md](CONTRIBUTING.md)。
- **如何卸载 DevCleaner？** Windows 在“设置 → 应用”卸载或删除解压目录；Linux `.deb` 用 `sudo apt remove devcleaner`，AppImage 直接删除文件。

## 界面截图（Windows 实际运行）

> 以下截图均来自 Windows Release 版真实运行（1600×1000，125% 缩放），可用 `docs/capture_windows.ps1` 重新抓取。

**磁盘选择与用户使用指引（首页）**

![磁盘选择与用户使用指引](docs/screenshots/01-disk-guide.png)

**编译链与驱动（真实检测出 MSVC 14.44 旧版 1.38 GB，标记为“建议卸载旧版”）**

![编译链与驱动](docs/screenshots/02-toolchains.png)

**操作日志（JSON Lines 记录）**

![操作日志](docs/screenshots/03-operation-log.png)

## 仓库结构

```text
devcleaner/
├── ui/                  # Flutter 桌面端（仅 windows、linux 平台）
│   ├── lib/
│   │   ├── core/        # dart:ffi 绑定（native_engine.dart）与 ScannerService
│   │   ├── models/      # 扫描树 / 进度 / 事件模型
│   │   └── pages/       # 侧边栏壳 + 磁盘选择/使用指引页 + 各清理模块页 + 规划中页
│   └── windows|linux/   # 平台构建脚本，自动调用 cargo 构建并打包核心库
├── core/                # Rust 核心引擎（cdylib + rlib）
│   └── src/
│       ├── task.rs      # CleanerTask 统一模块接口
│       ├── scanner.rs   # 多线程目录遍历 + NDJSON 事件流
│       ├── ffi.rs       # 稳定 C ABI（供 dart:ffi 调用）
│       └── platform/    # Windows / Linux 条件编译（受保护目录、链接检测）
├── rules/               # 社区可维护的 JSON 规则库（uv / pip / conda / npm / cargo / HF / Ollama ...）
├── packaging/           # 打包脚本与资源（Inno Setup、deb/AppImage 脚本、图标、polkit policy）
├── docs/                # 演示动图 demo.gif、Windows 实机截图 screenshots/、生成与抓图脚本
└── .github/workflows/   # release.yml：打 tag 自动构建 Windows + Ubuntu 产物并发布 Release
```

## 当前进度（阶段 1、2 已完成）

- [x] Flutter 桌面端（Windows、Linux）+ Rust 引擎 Monorepo 骨架
- [x] 统一 `CleanerTask` 接口 + `Engine` 任务注册表（按 task id 分发，全部经 C ABI 暴露）
- [x] Rust 多线程扫描引擎：线程池遍历、流式进度事件（每 80ms 推送）、取消、结果目录树
- [x] 安全基线：硬编码系统核心目录黑名单、跳过符号链接/目录联接/重解析点、受保护路径拒绝扫描
- [x] UI 端到端链路：输入目录 → 开始扫描 → 实时进度 → 带三态勾选框的目录树与已选体积统计
- [x] 阶段 2：
  - [x] 开发包缓存：`rules/*.json` 外部规则（uv / pip / conda / npm / cargo / huggingface / ollama / gradle / playwright），优先原生查询命令与原生命令清理，缺失时回退默认路径
  - [x] 历史安装包：Downloads / Desktop 扫描，后缀 + 文件魔数双重校验，默认筛选超过 30 天未修改
  - [x] 重复文件：三级漏斗（大小分组 → 头尾 4KB 部分 BLAKE3 → 全量 BLAKE3），SQLite 哈希缓存（path, size, mtime_ns）
  - [x] 通用移入回收站任务（Windows `SHFileOperationW` / Linux freedesktop Trash 规范），默认每组保留第一个副本
- [x] 阶段 3：
  - [x] 卸载残留：Windows 读取 32/64 位 HKLM/HKCU Uninstall 注册表白名单，Linux 读取 dpkg / flatpak / snap；`sysinfo` 校验运行进程；名称归一化模糊匹配后仅标记未命中、无进程占用且 30 天无写入的“疑似残留”
  - [x] 多版本编译链与驱动：Windows 解析 `pnputil /enum-drivers`（DriverStore 体积估算、`pnputil /delete-driver` 命令不加 `/force`）、`vswhere` + MSVC 目录、Windows SDK、CUDA Toolkit、rustup；Linux 解析 dpkg 旧内核、`/usr/local/cuda-*`、gcc/clang、rustup
  - [x] 只把“同系列存在更新版本”的旧版标记为建议卸载，展示体积与卸载命令 / 引导入口，提供复制命令入口，不做强制静默删除
- [x] 阶段 4：
  - [x] 已移除界面上的 Dry-Run 预演开关，所有清理按钮直接执行真实操作（默认移入系统回收站 / 工具原生清理命令）；引擎底层保留 `dry_run` 选项仅用于 CLI 与自动化测试
  - [x] 完整操作日志：每条清理/提权动作追加 JSON Lines 到 `<cache_dir>/logs/operations.log`，侧边栏「操作日志」页可查看
  - [x] 独立提权 helper `devcleaner_helper`：仅接受白名单动作（`delete_driver` 校验 `oem<数字>.inf` 且不带 `/force`、`apt_autoremove`、`apt_clean`），Windows 经 `ShellExecuteExW("runas")` 触发 UAC，Linux 经 `pkexec`（配套 `packaging/linux/dev.devcleaner.helper.policy`）；主程序始终保持普通用户权限
- [x] 阶段 5：
  - [x] `.github/workflows/release.yml`：监听 `v*` 标签推送（也支持手动 `workflow_dispatch`），矩阵构建 Windows（`windows-latest`）与 Ubuntu（`ubuntu-24.04`）
  - [x] Windows 产物：Portable `.zip` 绿色版（`packaging/windows/build_portable.ps1`）+ WiX 真 `.msi` 安装包（`packaging/windows/build_msi.ps1` + `devcleaner.wxs`，按用户安装无需管理员，自动下载便携版 WiX 3.14）+ Inno Setup `.exe` 安装包（`packaging/windows/devcleaner.iss`，默认按用户安装、无需管理员）
  - [x] Ubuntu 产物：`.deb` 包（`packaging/linux/build_deb.sh`，安装到 `/opt/devcleaner`，带 desktop 文件、图标、polkit policy）+ `.AppImage` 单文件版（`packaging/linux/build_appimage.sh`）
  - [x] Release job 汇总产物并生成 `SHA256SUMS.txt`，使用 `softprops/action-gh-release@v2` 发布
- [x] 阶段 6：
  - [x] 开源协议：Apache-2.0（见 `LICENSE`，含专利授权条款，适合被企业/商业项目采用）
  - [x] 贡献指南：`CONTRIBUTING.md` + `rules/README.md`（15 行 JSON 规则编写规范与安全红线）
  - [x] 赞助入口：`.github/FUNDING.yml`（GitHub Sponsors / Ko-fi / Buy Me a Coffee / 爱发电 / 微信页面占位，发布前替换为真实账号）
  - [x] 软件内克制引导：左侧导航栏底部「支持项目」入口；每次真实清理完成后结果横幅显示“本次为您释放了 XX 空间”并附轻量「支持项目」链接
  - [x] README 顶部 10 秒演示动图 `docs/demo.gif`（示意图，生成脚本 `docs/make_demo_gif.py`）与徽章、赞助说明

## 技术路线说明

- 引擎以 Rust `cdylib` 暴露稳定 C ABI，Dart 通过 `dart:ffi` 直接加载；扫描线程把 NDJSON 事件写入引擎队列，
  Flutter 侧以 25ms 轮询拉取并转为 `Stream`，避免跨线程回调传递指针的生命周期问题。
- 本机已安装 `flutter_rust_bridge_codegen`（v2.13.0），后续如需自动生成绑定可直接切换，无需改架构。
- 构建时会通过 `ui/windows/CMakeLists.txt`（或 `ui/linux/CMakeLists.txt`）自动执行
  `cargo build --release` 并把 `devcleaner_core.dll` / `libdevcleaner_core.so` 复制到可执行文件同目录。

## 工具链

| 组件 | 版本要求 | 验证方式 |
| --- | --- | --- |
| Flutter | 3.50+（含 Windows/Linux 桌面支持） | `flutter doctor` |
| Visual Studio（Windows） | 含 C++ 桌面开发负载 | `flutter doctor` |
| Rust | stable（`rustc` / `cargo` 在 PATH 中） | `cargo --version` |

若 `cargo` 未加入 PATH，可临时使用 `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`，或把 `%USERPROFILE%\.cargo\bin` 加入系统环境变量。

## 构建与测试

```powershell
# 核心引擎单测
cargo test --manifest-path core/Cargo.toml

# CLI 冒烟测试（直接看 NDJSON 事件）
cargo run --release --manifest-path core/Cargo.toml --bin scan_smoke -- "$env:TEMP"

# Flutter 静态分析与测试（含 Rust 引擎端到端测试）
cd ui
flutter pub get
flutter analyze
flutter test

# Windows Release 构建（会自动构建并打包 devcleaner_core.dll）
flutter build windows --release
```

## 安全红线（引擎底层写死）

1. 系统核心目录黑名单（`System32`、`SysWOW64`、`WinSxS`、`/usr/bin`、`/etc` 等）绝不触碰，遇到即跳过或拒绝扫描。
2. 遍历与后续查重严格跳过符号链接、目录联接与其他重解析点，硬链接不当作重复文件处理。
3. 清理默认移入系统回收站（可由用户从回收站还原）；工具原生清理命令会明确展示将执行的命令并写入操作日志。
4. 主程序始终以普通用户权限运行，系统级清理只由独立 helper（`runas` / `pkexec`）执行。
