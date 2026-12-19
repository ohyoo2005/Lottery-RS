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
- rusqlite：S0 暂用 0.32，M1 已升至 0.44（文档基线写 0.39，crates.io 现行为 0.44，测试全绿）。
- core 依赖方向：以 trait 注入仓储，`repo → core`（文档 §7.3 图示方向的精确表述，见根 AGENTS.md §2 注）。

**下一步**：S1 需求确认（FR/NFR 逐条标注）→ M1 数据与账号（V1 基线迁移、登录/RBAC/审计链/keyring）。

## 2026-12-20 · S1 需求确认

逐条核对设计文档 §5 需求矩阵。结论：**FR-01–FR-26、NFR-01–NFR-12 全部“确认”，无删除**；以下为核对中发现的需细化/需用户拍板的事项（变更控制 §5.3）。

### 实施期自行决定（可随时推翻，已按最保守方式落地）

| # | 事项 | 决定 | 依据 |
|---|------|------|------|
| D-1 | 页面级→按钮级权限继承映射，文档只给原则未给表 | 仅对无歧义的 `*:manage` 配对继承：prize/participant/user/role/backup/dict/sensitive/system:setting；`lottery:control`、`activity:*` 不做继承；7 个敏感码永不继承 | §12.2；`core::permission`，有单测锁定 |
| D-2 | operator 内置角色默认权限集 | 全部权限去掉：内定、审计链校验、重置/清除/恢复、明文导出、迁移、用户角色管理、菜单管理、系统设置、运维操作 | §12.2 “缺省无内定/无审计链校验”，其余按最小权限推断 |
| D-3 | `drawn_count` 维护方式 | V1 以两条触发器维护（INSERT / UPDATE OF claim_status 时重数“非作废”记录），不依赖应用层 | §8.4 备注“仅由触发器维护” |
| D-4 | 非 §10 列表中的通用 DB 错误无对应错误码 | `repo::Error` 兜底映射到 E1008，磁盘满→E1007，库损坏→E5005，打不开→E6001，审计触发器→E5006 | §11.1；不新增码以免破坏“单一权威表” |

### 设计文档内部不一致（**需你确认**）

1. **确认码字母表**：§12.5 写“字母表 23 字符（去 I O 0 1 Z）”，但所给字符串 `ABCDEFHJKLMNPQRSTUVWXY23456789` 实为 30 个。当前代码按给出的字符串实现；若要 23 字符请指明具体字符集。
2. **round_void 的合法前置态**：§9.2 状态图只有 `pending_confirm → voided`，迁移表却写“任意(非 voided) void(轮次)”。当前未实现，M3 实现轮次状态机前需确认以哪个为准。
3. **需求编号笔误**：§10 中 `R14`、`R15` 不存在（R 系列只到 R10），按 R1/R7 理解。
4. 设计文档 §6.1 rusqlite 基线写 0.39；crates.io 现为 0.44，已直接用 0.44（编译与全部测试通过）。

## 2026-12-20 · M1-a/b 数据与账号（进行中）

**已完成**
- `repo/migrations/V1__baseline.sql`：§8.3 全部 20 张表 + §8.4 视图 + 审计只增触发器 + drawn_count 触发器。
- `core::audit`：规范化 JSON、哈希计算、链校验（纯函数，6 个测试含删行/改行/改行重算哈希三种攻击）。
- `core::permission`：53 码清单、继承规则、三个内置角色。
- `core::password`：argon2id（m=19MiB,t=2,p=1）、密码策略。
- `repo`：错误转译、审计追加（与业务同事务）/全链校验、内置角色种子、`open_and_migrate`。
- 测试：触发器拒绝改/删、拆触发器后仍能发现篡改、审计随事务回滚无 seq 空洞、名额视图派生、唯一/CHECK/外键约束、磁盘库重开幂等。

**M1 尚未完成（下一批）**：登录/会话/锁定、keyring 主密钥 + 恢复码（T3）、手机号 AES-256-GCM、`auth_*` IPC 命令、`build.rs` 生成前端常量 JSON。
