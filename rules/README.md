# rules/

社区可维护的 JSON 清理规则库，由 Rust 引擎 `core/src/rules.rs` 加载，界面与引擎共用。

## 如何贡献一条规则

在 `rules/` 下新增 `<id>.json` 即可，**不需要改代码**。示例（`uv.json`）：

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

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `id` | 是 | 唯一标识，与文件名一致 |
| `name` | 是 | 界面显示名称 |
| `description` | 否 | 缓存说明 |
| `query` | 否 | 原生查询命令，stdout 最后一行为路径；失败时回退 `paths` |
| `paths` | 否 | 跨平台默认路径，支持 `~`、`%VAR%`、`$VAR` / `${VAR}` |
| `paths_windows` / `paths_linux` | 否 | 仅特定平台追加的路径 |
| `clean` | 否 | 工具原生清理命令；缺失时走“移入回收站” |
| `note` | 否 | 清理前注意事项 |

## 当前内置规则

`uv`、`pip`、`conda`、`npm`、`cargo`、`huggingface`、`ollama`、`gradle`、`playwright`

## 约束

- 路径必须来自工具官方文档确认的缓存位置，不得指向用户文档、项目源码或系统核心目录。
- 原生清理命令必须非交互；不确定时省略 `clean`。
- 详细规范与安全红线见仓库根目录 [CONTRIBUTING.md](../CONTRIBUTING.md)。

验证方式：

```powershell
cargo run --release --manifest-path core/Cargo.toml --bin task_cli -- dev_cache '{"rules_dir":"<repo>/rules"}'
```
