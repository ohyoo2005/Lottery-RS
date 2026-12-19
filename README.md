# Lottery-RS · 企业年会抽奖系统（Rust 重写版）

Rust + SQLite + Tauri 2 桌面应用。离线单机、数据落单文件 SQLite、公平性可验证（commit-reveal + 池快照）、审计哈希链。

- 设计文档：[`docs/design/Lottery-RS-design.md`](docs/design/Lottery-RS-design.md)
- 工程规范：[`AGENTS.md`](AGENTS.md) · 进度：[`worklog.md`](worklog.md)

## 快速开始

```bash
# Rust 三层（core / repo / ipc）
cargo test --workspace --exclude lottery-rs

# 前端
cd ui && npm ci && npm test && npm run build

# 桌面应用开发（需 Tauri 2 前置依赖）
npx --prefix ui tauri dev
```

## 目录

`crates/{core,repo,ipc}` · `src-tauri` · `ui` · `scripts` · `docs`

## 许可

MIT
