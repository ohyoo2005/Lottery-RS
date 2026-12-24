# AGENTS.md · Lottery-RS 工程总规范

> 给 AI 代理与新人的开发须知。**权威设计文档：`docs/design/Lottery-RS-design.md`**（以下简称“设计文档”）。本文件是它的执行摘要，冲突时以设计文档为准，并在 `worklog.md` 记录差异。

## 1. 项目是什么

企业年会抽奖系统 **Rust 重写版**：Rust + SQLite（rusqlite bundled）+ Tauri 2 桌面应用，前端 React 18 + TS strict + Ant Design 5（按需）；大屏动画用 React+CSS 自实现（未引入 lucky-canvas，PV-31）。离线单机，无任何自动外联。是 v1.4.1（Vue 3 单文件版）的功能全量平移 + R1–R10 业务闭环补齐。

## 2. 目录与分层（依赖方向：`ui → ipc → core`，`repo → core`；core 不依赖任何其他层）

| 路径 | 职责 | 模块规范 |
|------|------|----------|
| `crates/core` | 领域层：错误码/常量/状态机/抽奖引擎/审计链；**零 Tauri、零 rusqlite 依赖** | `crates/core/AGENTS.md` |
| `crates/repo` | 数据层：连接、PRAGMA、迁移器、仓储、备份读写 | `crates/repo/AGENTS.md` |
| `crates/ipc` | 命令层：统一包络、DTO、权限守卫；**禁止业务逻辑** | `crates/ipc/AGENTS.md` |
| `src-tauri` | Tauri 应用壳：窗口、生命周期、capabilities | `src-tauri/AGENTS.md` |
| `ui` | 前端：页面、api 封装、大屏舞台 | `ui/AGENTS.md` |
| `scripts` | 红线扫描、发版辅助 | `scripts/AGENTS.md` |
| `docs` | 设计文档与交付文档集 | `docs/AGENTS.md` |

> 注：设计文档 §7.3 写作“`core` 通过 trait 注入 `Repo`”，因此实际依赖是 `ipc/src-tauri → core`、`repo → core`（repo 实现 core 定义的 trait）。**禁止 core 反向依赖 repo/ipc/tauri。**

## 3. 阶段门禁（S0–S6）

不跳阶段、不省产出物。每完成一个阶段在 `worklog.md` 追加记录（含自检结果）再进入下一阶段。里程碑 M0–M5 与门禁见设计文档 §0.2 / §20。当前进度见 `worklog.md`。

## 4. 硬性红线（违反任意一条 = 返工）

完整表见设计文档 §0.3。开发时最常踩的：

- **T1** 抽奖随机只允许 `getrandom` OS 熵 → ChaCha20Rng；前端禁 `Math.random()`。
- **T2** 业务数据只存 SQLite；前端禁用 localStorage/sessionStorage 存业务数据。
- **T3** 密钥不进源码；主密钥只在 OS keyring；派生用 argon2id。
- **T4** IPC 只传 serde 纯 JSON DTO。
- **T5** 库表变更只走迁移器（`PRAGMA user_version`），失败阻断启动；已有迁移文件**永不修改**。
- **T6** SQL 一律参数绑定。
- **A1** `audit_log` 只增（无 UPDATE/DELETE 语句 + DB 触发器兜底）。
- **A2** 手机号明文生命周期最小化；落库 AES-256-GCM；日志/界面一律掩码。
- **F1–F4** 公平性：先冻结池+公示 seed_hash；动画只是表演；内定必须披露；`BEGIN IMMEDIATE` 串行化。
- **U1–U3** 全中文且错误含“下一步”；全局单模态结果层；预览与大屏同组件同管道。

## 5. 编码规范

- Rust：`cargo fmt`；`clippy -D warnings`；生产代码 **禁止 `unwrap()/expect()`**（workspace lint `deny`，测试豁免）；core/repo 禁止 panic。
- TS：strict 全开，禁 `any`；ESLint 已内置 T1/T2 禁词。
- 提交：Conventional Commits（`feat/fix/docs/test/chore/refactor`）；每个提交可编译；**先补测试再实现**；文档与代码同 PR。
- 注释：业务函数中文注释；公共 API 写 rustdoc/TSDoc。
- 错误码以 `crates/core/src/error.rs` 为唯一权威；新增码必须带中文文案（含下一步）。
- 常量/枚举/权限码以 `crates/core/src/constants.rs`（权限码与继承在 `permission.rs`）为权威；前端禁止手写重复常量（`ui/src/gen/` 由构建生成，禁止手改）。

## 6. 本地验证命令（提交前必须全绿）

```bash
bash scripts/redline-grep.sh
cargo fmt --all -- --check
cargo clippy --workspace --exclude lottery-rs --all-targets -- -D warnings   # CI 分开跑，Tauri 壳见下
cargo test --workspace --exclude lottery-rs
cargo run -q -p lottery-core --example gen_constants -- --check   # 前端常量与 Rust 源一致
cargo clippy -p lottery-rs --all-targets -- -D warnings            # Tauri 壳（需 Linux 系统依赖，见 src-tauri/AGENTS.md）
cd ui && npm run typecheck && npm run lint && npm test && npm run build
cd ui && npm run e2e                                                # Playwright，需本机 Chrome
```

`src-tauri`（包名 `lottery-rs`）需要系统 WebView 依赖，`default-members` 默认排除，需显式 `-p lottery-rs`；CI 的 `shell`（Linux clippy）与 `desktop`（Windows 编译）任务覆盖它。

## 7. CI/CD

- `.github/workflows/ci.yml`：红线扫描 / Rust（fmt+clippy+test）/ 前端 / 质量门禁 / Tauri 壳编译（详见 §10）。
- `.github/workflows/release.yml`：打 `v*` 标签 → 三平台安装包与绿色版 + `SHA256SUMS.txt` → 草稿 Release（详见 §10）。
- 依赖更新：`.github/dependabot.yml`（周更）。

## 8. 不确定时怎么办

设计文档未规定的细节，**先查官方文档**（Tauri 2 / rusqlite / Ant Design 5），不要凭记忆臆造 API；需求变更走设计文档 §5.3 变更控制（先记 worklog 再改）。

## 9. 当前状态（v0.2.1，2026-12-24）

M0–M5 功能已齐，CI 与多平台打包已具备，处于真机实测阶段（见 `worklog.md`、`docs/design/pending-validation.md`、`docs/降级矩阵.md`、`docs/扩展设计.md`）。关键新增约定：
- **迁移 V3**（`archived_at`、`pwd_changed_at`）已是已发布迁移，**勿改**，V1–V4 均冻结。
- **复算快照 pool-v2**：`member_hash` 仅含 `id|weight`，不含工号/姓名；匿名化同时清 `pool_member`。
- **审计明细禁止出现**：手机号、姓名、工号、敏感词、口令（只记实体 id）。
- **种子封存**：`round::set_seed_key` 由 `ipc::boot` 装载，无密钥环时降级明文。
- **账号/角色管理**已具备（`repo::users`、`ipc::admin_cmds`）：不可越权授权，最后管理员/自身受保护。
- **降级**：库损坏无备份→新空库；备份冗余 `data.backup_mirror_dir`；磁盘守卫覆盖抽取/导入/迁移。
- 待办：真机用例、真实 v1.4.1 备份预检、代码签名（见 `docs/用户测试报告.md`、待验证清单）。

## 10. CI 与发版（以本节为准，覆盖 §7 旧描述）
- `ci.yml`：红线 / Rust / Tauri 壳 Linux clippy / 前端（含体积预算与 `npm audit`）/ 质量门禁（core 覆盖率 ≥85%、release 下 `--ignored` 卡方与性能）/ Windows 与 macOS 壳编译。
- `release.yml`：Windows（NSIS + 绿色 zip）、macOS 通用（dmg + app zip）、Linux（deb/rpm/AppImage/tar.gz）+ `SHA256SUMS.txt`；`v*` 标签生成**草稿** Release。
- 运行日志 `ipc::runlog`：禁止写错误文案、审计明细、个人信息。

## 11. 实机反馈轮约定（2026-12-24，v0.2.0）
- **V4**（`media_asset`）随 0.2.0 发布后即冻结；V1–V3 已冻结。
- 新增输入框必须同时做前端过滤（`ui/src/utils/validators.ts`）与后端复核（`core::roster` 等）。
- 新增列表必须分页（`utils/pagination.ts`）；新增审计动作须在 `utils/auditLabels.ts` 给中文（有测试拦截）。
- 新增页面/菜单须补 `ui/e2e/`。
- 运行日志允许记录**脱敏后的**脚本错误（`ipc::diag::scrub`，PV-63）；仍禁止审计明细与个人信息。
- 危险操作（如数据重置）后端复核管理员密码。
- 用户验收用例见 `docs/用户测试报告.md`，测试数据见 `docs/testdata/`。

## 12. 0.2.1 约定（2026-12-24）
- 开奖引导规则在 `ui/src/utils/drawGuide.ts`；改轮次/活动状态机必须同步。
- 内置使用说明改内容要提升 `HELP_VERSION`；界面文案、使用说明与 `docs/` 随功能同一提交更新。
- 内置角色权限启动时同步；新权限要判断是否加入 operator 排除清单。
- 读取失败不得静默吞掉：提示用户发生了什么、接下来怎么办。
