# worklog · Lottery-RS 工作日志

> 每个阶段完成后追加一条（含自检结果）。需求/设计变更先记此处再改文档（设计文档 §5.3）。

## 2026-12-19 · S0 环境与骨架（M0）

**仓库核查**：`ohyoo2005/Lottery-RS` 为空仓库（仅 Initial commit + MIT LICENSE + Rust `.gitignore`），无冲突内容，在 `main` 上直接开工。

**本次产出**
- Cargo workspace：`crates/core`、`crates/repo`、`crates/ipc`、`src-tauri`；`default-members` 排除需 WebView 的 `src-tauri`。
- core：`ErrorCode` 全量 E1001–E6004（§11.2，宏保证文案一一对应）、数值常量（§12.5）。
- repo：PRAGMA 基线（§8.1）、迁移器（user_version 递进、事务回滚、版本不连续/库更新于程序均报错）。
- ipc：统一响应包络、`app_hello` 连通命令。
- src-tauri：窗口、capabilities 最小权限、CSP 收紧、`app_hello_cmd`。
- ui：Vite + React 18 + TS strict + antd `zh_CN`；`api/envelope`（含单测）；ESLint 内置 T1/T2 禁词。
- 工程：`scripts/redline-grep.sh`、CI（红线/Rust/前端/Windows 壳）、Release（NSIS + 便携 zip + SHA256SUMS）、Dependabot。
- 文档网：根与 `crates/*`、`src-tauri`、`ui`、`scripts`、`docs` 各有 `AGENTS.md` + `CLAUDE.md`；设计文档入库 `docs/design/`。

**自检结果（本地）**
- `cargo fmt` 零 diff；`clippy --workspace --exclude lottery-rs --all-targets -D warnings` 零告警；`cargo test` 11 个测试全绿。
- 红线脚本：正向通过，构造 `Math.random()` 的负向测试正确失败。
- ui：`typecheck` / `lint` / `test`（2 个）/ `build` 全绿，主 JS 约 95KB gzip。

**未在本地验证**
- `src-tauri` 编译与 NSIS 打包（沙箱无 WebKitGTK / Windows），交由 CI `desktop` 任务与 `release` 工作流。
- 占位图标由 `ui/app-icon.png` 经 `tauri icon` 在 CI 生成；需用户提供正式图标。

**设计文档偏差记录**
- rusqlite 暂用 0.32（文档基线写 0.39）：以 crates.io 实际可解析版本为准，M1 前复核升级。
- core 依赖方向：以 trait 注入仓储，`repo → core`（文档 §7.3 图示方向的精确表述，见根 AGENTS.md §2 注）。

**下一步**：S1 需求确认（FR/NFR 逐条标注）→ M1 数据与账号（V1 基线迁移、登录/RBAC/审计链/keyring）。
