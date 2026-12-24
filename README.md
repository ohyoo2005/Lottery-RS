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

# 端到端测试（模拟 Tauri 接口，需 Chrome）
cd ui && npm run e2e

# 桌面应用开发（需 Tauri 2 前置依赖）
npx --prefix ui tauri dev
```

## 功能概览（0.2.1）
抽奖配置向导 · 开奖“下一步”引导 · 开奖确认前自动复算与整场校验 · 公平性报告导出 · 无边框全屏大屏/现场模式 · 可配置背景图与音效 · 托盘与关闭确认 · 名单/奖项/活动管理 · 中奖核验与回看 · 审计与备份 · 诊断包导出。

验收用例：[`docs/用户测试报告.md`](docs/用户测试报告.md) · 测试数据：[`docs/testdata/`](docs/testdata/README.md)

## 目录

`crates/{core,repo,ipc}` · `src-tauri` · `ui` · `scripts` · `docs`

## 许可

MIT
