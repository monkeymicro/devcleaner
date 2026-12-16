面向程序员的跨平台桌面清理工具，最佳实践是采用 **Flutter（桌面 UI）+ Rust（底层扫描与清理引擎）** 架构，将界面、扫描规则库和系统提权操作彻底解耦。如果希望完全零学习成本复用现有工程栈，底层引擎也可以用 **C++20 + `dart:ffi`** 替代 Rust，整体架构保持不变。

### 推荐仓库结构

采用 Monorepo 管理，把“规则配置”和“执行代码”分离，方便开源社区直接提 PR 补充新的开发工具缓存规则：

```text
devcleaner/
├── ui/                     # Flutter 桌面端（仅启用 windows、linux 目录）
├── core/                   # 核心引擎（Rust crate 或 C++20 动态库）
│   ├── scanner/            # 多线程遍历、三级漏斗 BLAKE3 去重、SQLite 哈希缓存
│   ├── rules/              # JSON 规则解析器
│   ├── platform/
│   │   ├── windows/        # 注册表、pnputil、vswhere、UAC 提权调用
│   │   └── linux/          # dpkg/apt、pkexec、XDG 残留、多版本 CUDA/GCC 检测
│   └── helper/             # 独立轻量 CLI 可执行文件（用于按需提权执行系统级清理）
├── rules/                  # 社区可维护的 JSON 规则库（uv.json、conda.json、hf.json 等）
└── .github/workflows/      # Windows + Ubuntu 双平台 CI 自动构建与 Release 发布
```

---

### 分阶段实现路线

1. **搭建 Flutter 与底层引擎的跨平台通信骨架:** 仅启用 Windows 与 Linux 桌面端，移除移动/Web 目标.
使用 `flutter create --platforms=windows,linux ui` 初始化前端。推荐接入 `flutter_rust_bridge`（v2）自动生成异步 FFI 绑定，让引擎层通过 Stream 实时把扫描进度（已扫文件数、当前路径、可释放体积）推送给 Flutter，保证 UI 始终满帧不卡顿。

此时先跑通一条端到端链路：**UI 点击“扫描” → 引擎多线程遍历目录 → 流式回传结果 → UI 渲染带勾选框的树形列表**。引擎侧同时抽象出统一的 `CleanerTask` 接口，后续每个清理模块都作为独立插件接入。

2. **实现通用高价值模块（MVP 第一版）:** 无需管理员权限，先交付 80% 的核心释放空间.
优先开发 Windows 和 Ubuntu 逻辑完全一致、零系统崩溃风险的三大模块：

* **开发包缓存清理**：通过外部 `rules/*.json` 驱动，优先执行工具原生命令查询路径与清理（如 `uv cache dir` / `uv cache clean`、`pip cache dir`、`conda info --json`、`npm`、`cargo`、HuggingFace/Ollama 模型缓存）。命令缺失时再回退到默认路径扫描。
* **历史安装包清理**：扫描 `Downloads`、`Desktop` 等目录，匹配 `.exe`、`.msi`、`.deb`、`.AppImage`、`.tar.gz` 等后缀并校验文件魔数，默认筛选“超过 30 天未修改”的文件。
* **跨目录重复文件查重**：面向 `pdf`、`docx`、`png`、`jpg` 等文档与图片，落地工业界“三级漏斗”算法（**文件大小分组 → 头尾 4KB 部分 BLAKE3 哈希 → 全量 BLAKE3 哈希**）。将 `(路径, 修改时间, 大小) → 哈希` 写入本地 SQLite，二次扫描直接命中缓存。

3. **攻克 Windows 与 Ubuntu 平台专属模块:** 通过条件编译隔离两套系统 API.
在 `platform/windows` 和 `platform/linux` 下分别实现驱动、多版本编译链和卸载残留检测（具体检测指令见下方对照表）：

* **卸载残留识别**：先采集系统已安装软件白名单，再扫描用户配置目录（Windows 的 `AppData` / `ProgramData`，Ubuntu 的 `~/.config` / `~/.local/share`）。名称归一化后未命中白名单、无关联运行进程（用 `sysinfo` 校验）、且目录超过 30 天无写入的，标记为“疑似残留”。
* **多版本编译链与驱动提示**：按设备类或工具链名称聚合版本号，只把“同系列存在更新版本”的旧版标为建议卸载，**不做强制静默删除**，而是展示每个版本的占用体积和一键卸载命令/引导入口。

4. **构建安全红线与按需提权架构:** 严禁整个 Flutter 程序以管理员或 root 身份运行.
清理工具一旦误删就会丧失全部用户口碑，必须在引擎底层写死四层防护：

* **硬编码黑名单与链接保护**：绝对禁止触碰系统核心目录（`Windows\System32`、`WinSxS`、`/usr/bin`、`/etc` 等）；遍历和去重时严格跳过符号链接（Symlink）和硬链接（Hardlink），避免把硬链接当成重复文件删毁源文件。
* **默认进回收站与 Dry-Run**：文档、安装包和普通残留目录默认使用系统原生回收站 API（如 Rust `trash` crate），并提供“仅模拟清理（Dry-Run）”开关与完整操作日志。
* **独立提权子进程（Privileged Helper）**：主程序始终以普通用户权限运行（Ubuntu 下用 root 跑 GTK/Flutter 还会触发 Wayland/X11 权限报错）。只有当用户勾选了删除旧驱动、清理 `/var/cache/apt` 或旧版系统级编译链时，主程序才把待清理清单通过本地 IPC 发给轻量 `helper` CLI：Windows 通过 `ShellExecuteExW("runas")` 触发 UAC，Ubuntu 通过 `pkexec` 唤起 Polkit 认证窗口。

5. **配置 GitHub Actions 双平台自动打包与 Release 发布:** 由 CI 直接构建产物，建立开源用户的二进制信任.
不要在本地编译后手动上传安装包，直接配置 `.github/workflows/release.yml`，监听 `v*` 标签推送，使用构建矩阵同时产出双平台安装包并自动上传到 GitHub Releases：

* **Windows (`windows-latest`)**：产出 **Portable `.zip` 绿色版**（程序员最偏爱，解压即用）+ **Inno Setup `.exe` 安装包**。
* **Ubuntu (`ubuntu-24.04`)**：产出标准 **`.deb` 包**（适配 Ubuntu 桌面生态）+ **`.AppImage` 单文件版**（免安装跨发行版运行）。
* **校验文件**：CI 结尾自动生成 `SHA256SUMS.txt` 一并附在 Release 页面，供用户验证产物未被篡改。

6. **完成开源仓库包装与 Donate 变现闭环:**
* **开源协议选择**：推荐 **MIT / Apache-2.0**（降低开发者参与 PR 的心理门槛）或 **GPL-3.0**（防止闭源商业公司直接套壳拿去卖钱）。
* **配置赞助入口**：在仓库根目录添加 `.github/FUNDING.yml`，同时挂上海外通道（GitHub Sponsors、Ko-fi / Buy Me a Coffee）和国内通道（爱发电 / 微信赞赏码页面），GitHub 仓库顶部会自动亮出 **Sponsor** 按钮。
* **软件内克制引导**：绝对不要弹窗催捐或锁功能。只在左侧导航栏底部放一个安静的“支持项目”入口，并在每次清理完成显示“本次为您释放了 XX.X GB 空间”的结果卡片角落，附上一行轻量的捐赠链接。

---

### Windows 与 Ubuntu 平台专属能力对照表

两套系统的底层工具链差异很大，建议直接按此表映射 `platform/` 目录下的具体实现：

| 功能模块 | Windows 实现方案 | Ubuntu (Linux) 实现方案 |
| :--- | :--- | :--- |
| **过旧驱动 / 内核** | `pnputil /enum-drivers` 解析 DriverStore，按原始 INF 分组对比版本；调用 `pnputil /delete-driver oemXX.inf`（不加 `/force`）安全删除 | 检索已安装但非当前运行的旧内核（`dpkg -l 'linux-image-*'` 对比 `uname -r`）及孤立驱动模块，引导 `apt autoremove --purge` |
| **多版本编译链与 SDK** | 调用 `vswhere.exe -all -format json` + 扫描 `VC\Tools\MSVC\*`、Windows SDK 注册表、`CUDA Toolkit` 多版本目录；拉起 `vs_installer.exe` 或原卸载程序 | 扫描 `/usr/local/cuda-*`（识别非默认软链指向的旧版 CUDA）、多版本 `gcc-*`/`clang-*`、`rustup toolchain list` 中的过旧工具链 |
| **软件卸载残留** | 对比 32/64 位 `Uninstall` 注册表键，排查 `AppData\Local`、`AppData\Roaming`、`ProgramData` 中的非活跃孤立目录 | 扫描 `dpkg -l` 状态为 `rc`（已删软件但残留配置）的包、`flatpak uninstall --unused`、`snap list --all` 中 `disabled` 的历史版本，以及 `~/.config` 孤立目录 |
| **通用系统包缓存** | Windows Update 缓存、Winget / Chocolatey / Scoop 缓存目录 | `/var/cache/apt/archives`、`~/.cache` 大体积陈旧目录、`journalctl --vacuum-size` 过长系统日志 |
| **提权方式** | 仅对 `helper.exe` 触发 UAC（`runas`） | 仅对 `helper` 二进制调用 `pkexec`（配套安装 Polkit `.policy` 文件） |

---

### GitHub Actions 自动发布关键配置片段

在 `.github/workflows/release.yml` 中保持结构简洁，发布新版本时只需在本地执行 `git tag v0.1.0 && git push origin v0.1.0`，即可全自动完成构建与发布：

```yaml
name: Release Desktop Builds
on:
  push:
    tags: ['v*']

jobs:
  build:
    strategy:
      matrix:
        include:
          - os: windows-latest
            target: windows
          - os: ubuntu-24.04
            target: linux
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: subosito/flutter-action@v2
        with:
          channel: stable
      - uses: dtolnay/rust-toolchain@stable

      - name: Install Linux Dependencies
        if: matrix.target == 'linux'
        run: sudo apt-get update && sudo apt-get install -y clang cmake ninja-build pkg-config libgtk-3-dev liblzma-dev

      - name: Build App
        working-directory: ui
        run: flutter build ${{ matrix.target }} --release

      # 后续接打包脚本（Windows: zip + iscc InnoSetup；Linux: dpkg-deb + appimagetool）
      # 最后用 softprops/action-gh-release@v2 上传产物与 SHA256SUMS.txt
```

---

### Donate 模式跑通的三个关键抓手

程序员群体对免费开源工具的付费意愿，高度集中在**“省大心”**和**“极度可信”**两件事上：

1. **首版就把“省出几十 GB”做到肉眼可见**：在 README 顶部放一张 10 秒 GIF 动图，演示一键扫出 `uv` + `conda` + 旧版 `MSVC/CUDA` + 重复安装包共释放 45 GB 空间，这是在 Reddit（`r/programming`、`r/linux`、`r/LocalLLaMA`）、Hacker News 和 V2EX 拿 Star 最快的办法。
2. **把“为什么安全”写进产品设计**：开源清理软件最大的推广阻力是用户怕把开发环境删崩。在 UI 里清晰展示“将执行什么命令 / 移入回收站还是永久删除 / 命中哪条 JSON 规则”，透明感本身就是核心竞争力。
3. **靠规则库留住社区贡献者**：把 `rules/*.json` 的编写规范写进 `CONTRIBUTING.md`。当别人只需提一个 15 行的 JSON PR 就能支持清理 Docker BuildKit、Gradle 或 Playwright 浏览器缓存时，项目就能靠社区滚雪球，持续带来新流量与捐赠。