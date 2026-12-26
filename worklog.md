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

## 2026-12-20 · 用户决策落实

- 确认码字母表：按实际 30 字符字符串；设计文档 §12.5 勘误。
- 轮次作废：以状态图为准，仅 `pending_confirm → voided`；设计文档 §9.2 迁移表“任意非 voided”一行已删并加修订说明；`finished` 之后只能逐条 `win_void`。
- 权限继承映射 / operator 默认权限集：维持最小权限实现。
- 其余存疑项统一登记于 `docs/design/pending-validation.md`，**全项目开发完成后回溯业务验证**。
- 顺带勘误设计文档中不存在的需求编号 R14/R15。

## 2026-12-20 · M1 第二批：认证、密钥与手机号加密、可登录的壳

**已完成**
- core：`crypto`（AES-256-GCM 手机号加解密、掩码、主密钥、恢复码包裹/解包、`random_below` 拒绝采样）、`keystore`（`KeyStore` trait + 内存/失效实现）、`session`（令牌与锁定纯逻辑）、`password::generate_initial_password`、`permission::effective_permissions`。
- repo：`keys`（主密钥编排：首次生成/正常/降级 D3/需恢复码 E5003/恢复码恢复）、`auth`（登录失败也提交计数与审计、5 次锁 10 分钟、防用户名枚举、会话 12h、改密重建会话、首个管理员及重启重签发）。
- ipc：`guard`（会话+权限守卫、panic 兜底 E6003、锁中毒兜底）、`auth_cmds`（auth_login/logout/me/change_password）、`boot`（启动编排、一次性机密展示、`key_recover`）。机密类型手写 `Debug` 防泄露。
- src-tauri：命令接线 + keyring 适配（按平台开启后端特性）；**本次起在本地 Linux 真实编译并 clippy 通过**（已安装 Tauri 2 系统依赖）。
- ui：登录 / 强制改密 / 首次运行凭据展示 / 恢复码 / 主页壳；令牌仅存内存；常量由 Rust 单源生成。
- 工程：`gen_constants` 生成并在 CI 校验前端常量；新增 Linux 壳 clippy 任务；补齐 `@tauri-apps/cli` devDependency（S0 遗漏：CI 的 `tauri icon` 此前会因缺 CLI 失败）；提交占位图标（桌面端）。

**自检（本地）**：core 35 / repo 36 / ipc 15 / ui 4 个测试全绿；fmt、clippy（含 src-tauri）`-D warnings` 零告警；红线脚本通过。

**设计偏差/注意**
- 常量生成用 example + CI diff（PV-09）；keyring 条目账号用固定名 `master-key`（PV-10）；首次运行机密仅内存，重启前未登录则重签发管理员初始密码（PV-11）。
- 启动期失败目前仅写 stderr（Windows 发布版无控制台，用户看不到）——**原生错误框与损坏自愈在 M4（D1）补**，已登记 PV-12。
- keyring 的 Windows/macOS 后端未在本机运行验证（仅 Linux 编译）；Linux 沙箱无 Secret Service，走 D3 降级路径。

**M1 门禁核对（设计文档 §20）**：迁移器+全表 DDL ✔；登录/RBAC/审计链 ✔；keyring ✔（Windows 实机待验）；触发器与链测试 ✔；schema 冻结 ✔。

## 2026-12-21 · M2 筹备功能

**已完成**
- core：`roster`（工号/姓名/手机号/权重/标签校验、敏感词命中、头像校验、LIKE 转义）、`xlsx`（calamine 读 / rust_xlsxwriter 写，防公式注入）、`settings`（键白名单+取值校验）、`activity`（状态机 §9.1、活动/奖项/策略校验）、`sanitize`（帮助文章 ammonia 白名单）、`permission::permission_label`（53 码中文名，PV-08 已解决）。
- repo：迁移 **V2 `activity_member`**（PV-15）；`participant`（CRUD/回收站/彻底删除/排序/头像/导入/导出/模板，手机号 AES-GCM 落库+掩码）、`prize`、`activity`（活动 CRUD、奖项绑定、名单池增删/复制、状态迁移、样式）、`rule`（内定/禁奖）、`setting`、`support`（字典/敏感词/帮助）、`seed_defaults`（人员类型字典 + 6 篇使用说明）。全部写操作与审计同事务。
- ipc：`prep_cmds` 47 个命令，权限按 §10.2 逐条守卫（内定需 `strategy:fixed`、明文导出需 `participant:export` + `export:plain_phone`）；二进制 base64 进出。
- src-tauri：`prep.rs` 转发层。
- ui：管理端外壳（权限过滤菜单、空闲锁屏）+ 名单/奖项/活动（奖项绑定、名单池、策略）/设置/字典/敏感词/帮助 7 页；主题单写者 `api/theme.ts`；页面按需加载。

**自检（本地）**：core 65 / repo 83 / ipc 25 / ui 7 个测试全绿；fmt、clippy（含 src-tauri）`-D warnings` 零告警；红线脚本、常量一致性通过。

**M2 门禁（§20）核对**：API 集成测试齐 ✔（ipc 层覆盖权限矩阵、双权限导出、强制改密闸门、审计链完整）；**导入 2 万行达标** ✔（debug 构建约 1.2 秒，测试内断言 <30s）；筹备闭环可用 ✔（名单→奖项→活动→绑定→名单池→策略→激活）。

**新增待验证项**：PV-15…PV-27（见 `docs/design/pending-validation.md`），PV-13 已调整、PV-08 已解决。

**未验证**：前端页面未在真实 Tauri 窗口中人工点测（沙箱无显示环境）；CI 仍待仓库改公开后首次实跑。

## 2026-12-21 · M3 抽奖核心

**已完成**
- core：`draw`（轮次状态机 §9.2、seed/seed_hash/member_hash/eligible_hash、加权 Fisher–Yates + ChaCha20、内定优先、领奖码），新增依赖 `rand_chacha`（随机只来自 OS 熵种子 → ChaCha20，红线 T1）。
- repo：`round`（轮次增删改、冻结生成池快照+种子、解冻、开始、**抽取单事务**含 E4008 哨兵、收束/确认/作废（仅待确认态）、补抽、`verify` 逐次重放复算、启动扫描、`display_state`）；全部写操作 `BEGIN IMMEDIATE` + 同事务审计。
- ipc：`round_cmds`（轮次/抽取/大屏状态/事件回看/复算，权限 control/draw/record:view/登录态）。
- src-tauri：`round.rs` 转发 + `draw://state`、`draw://winners` 事件（事务提交后才广播）+ `window_open` 大屏/预览窗口；capabilities 加入 display/preview 窗口。
- ui：抽奖控制台（轮次四步、预览、复算验证、未完成轮次提示）、共用舞台组件 `Stage`（4 种模式）、大屏页 `#/display`、样式解析 `display/style.ts`。

**自检（本地）**：见 PR 描述中的验证结果。

**M3 门禁（§20）核对**：四步+池快照+commit-reveal ✔；公平性统计（卡方）单元测试 ✔（未进 CI 独立任务，PV-36）；U3 同组件测试 ✔（源码级断言，未做 E2E）；**性能 30fps/千人名单未实测**（PV-31）；样式系统仅最小实现（PV-29）。

**新增待验证项**：PV-28…PV-36。

**未验证**：真实 Tauri 窗口（大屏/多窗口事件/动画）未点测；CI 未实跑。

## 2026-12-22 · M4 备份与数据资产

**已完成**
- core：`crypto` 增加备份封装 `seal_backup/open_backup`（`LRSBK1`+argon2id+AES-GCM，口令错/篡改 → E5001）；`permission` 中 `backup:restore` 不可继承。
- repo：`win`（核销/弃奖/作废/确认码精确查询/统计/台账导出）、`auditq`（筛选/导出/哈希链校验）、`report`（公平性报告 HTML）、`backup`（创建/校验/恢复含保护性备份与回滚/保留策略/自动备份重试）、`sys`（健康检查、数据重置、D1 启动恢复、写入守卫）；`round::quota_left` 统一名额语义。
- ipc：`ops_cmds` 全套命令与权限守卫；`round_cmds` 加磁盘守卫（D2）；`AppState` 增加备份目录与恢复说明。
- src-tauri：`ops.rs` 转发；启动走 `open_with_recovery` + 启动自动备份；`round_confirm` 后自动备份（失败发 `system://degraded`）。
- ui：中奖核验、审计日志、运维与备份 3 页。

**自检（本地）**：见 PR 描述中的验证结果。
**新增待验证项**：PV-37…PV-46（PV-30 已解决）。
**未验证**：真机点测、混沌演练、跨平台密钥环、CI 实跑。

## 2026-12-22 · M5 迁移与交付 + M4 遗留

**已完成**
- core：`legacy_decrypt_phone`（旧系统手机号解密，PBKDF2）。
- repo：`pii`（隐私声明、匿名化、保留期清除）、`dbview`（数据浏览/统计）、`legacy`（v1.4.1 迁移：预检回滚/正式落库、手机号重加密、key_mismatch、行数核对）、`chaos_tests`（崩溃矩阵四时点 + 审计链重开）。
- ipc：`m5_cmds`；src-tauri：`m5.rs` 转发（含关于页主程序 sha256）。
- ui：旧系统迁移页、隐私声明弹窗、降级事件横幅（D10）、抽奖页异常恢复向导（D11）、名单页“清除个人信息”、运维页数据浏览/保留期清除/关于。
- 文档：《快速入门指南》（含 40 项 UAT）、《运维手册》、《代码维护指南》、《解压必读》、《DoD 验收清单》。

**新增待验证项**：PV-47…PV-52。
**未验证**：真机点测、进程级崩溃演练、迁移用真实 v1.4.1 备份、CI 实跑、安装包体积。
**下一阶段**（用户已安排）：统一处理 PV、修复 GitHub 编译错误项、整体业务联调与闭环测试。

## 2026-12-23 · PV 加固轮（分支 feat/pv-hardening）

**已完成**
- PV-48 哈希化快照 pool-v2；PV-35 种子封存；PV-33 冻结后规则锁定；PV-17 密码策略+有效期；PV-21/29 样式 Schema+页面；PV-41 新空库兜底；PV-12/22/43 原生对话框；PV-44/45 磁盘守卫、告警队列、定时自动备份、冗余备份目录；PV-47 `archived_at`（V3）；PV-49 迁移探测/覆盖项；PV-50 确认；PV-51 真实 SIGKILL 测试；PV-52 流式哈希；PV-31 自动简化模式。
- 闭环缺口：账号/角色管理（后端+UI）；审计不再记姓名/工号。
- 测试：新增 `lifecycle_tests` 全链路闭环。
- 文档：扩展设计、降级矩阵、PV 清单、各模块 AGENTS 与运维/入门/DoD/维护指南同步。

**新增待验证项**：PV-53…PV-58。
**未验证**：真机（原生对话框/密钥环/多窗口/断电）、真实 v1.4.1 备份迁移预检、CI 实跑（下一轮）。

## 2026-12-23 · 合入 main、CI 与多平台打包（分支 feat/release-ci）

**发现**：PR #2–#19 合并进了各自上一级分支，`main` 仅有 S0；经 PR #20 一次性合入。
**纠正**：上一轮“全部开发完成”有遗漏（运行日志、抽奖回看、现场登记、仪表盘、质量门禁），本轮补齐。
**完成**：`ipc::runlog`；三个页面；审计员只读回看；卡方全量与性能测试；CI 质量门禁；多平台发版工作流；`vitest 5`/`vite 7`/`thiserror 2`。
**仍未做**：Playwright E2E（PV-60）、代码签名（PV-59）、真机 UAT/性能帧率/硬件降级演练、真实旧备份迁移。
- PR #21 合入后三平台打包通过；bot PR 已合并或说明后关闭。`v0.1.0` 标签推送被会话代理拒绝（403），需维护者本地 `git tag v0.1.0 && git push origin v0.1.0`。

## 2026-12-24 · 实机反馈 15 项（分支 feat/onsite-feedback，版本 0.2.0）

**完成**：全屏/现场模式、背景图与音效（迁移 **V4 `media_asset`**）、最小化与托盘与关闭确认、菜单图标、JSON 解析错误修复、审计中文化、迁移测试数据、配置向导、健康状态 30s 刷新、输入限制、重置需管理员密码、列表分页、错误兜底与诊断包、Playwright E2E（PV-60）。
**变更控制（设计文档 §5.3）**：原因=实机反馈；影响=新增表与命令、`data_reset` 入参、设置键 `display.sfx_*`；结论=见设计文档末尾附录。
**过程中修复**：迁移逐人 PBKDF2（改为派生一次）；`lifecycle_tests` 偶发失败（工号前缀与十六进制哈希撞车）；100 人中奖名单超出屏幕。
**说明**：此前奖项/活动页从未在真实界面中运行过测试，问题 4 因此漏出；现由 E2E 覆盖。
**未验证**：真机窗口/托盘/第二屏/声音；真实 v1.4.1 备份。
**新增待验证项**：PV-63…PV-70。

## 2026-12-24 · 开奖引导、按原则回溯 PV、文档同步（分支 feat/draw-flow-and-rbac，版本 0.2.1）

**原因**：实机反馈“向导走完不知道如何开始抽奖”；业务方给定存疑项处理原则；文档与现状不一致。
**完成**：开奖下一步引导条（轮次表移到预览上方）；整场复算校验与确认前自动复算；操作员收回 `setting:edit`、内置角色启动同步；改密错误计入锁定；开奖中禁止重置；数据库自愈后强制确认；输入过滤与读取失败提示；内置使用说明重写并可升级；帮助页两栏样式统一；文档同步。
**过程中发现并修复**：补抽轮显示剩余 0 导致无法抽取；公平性报告只有接口没有界面入口；告警横幅关闭后未清除告警。
**变更控制**：见设计文档末尾 0.2.1 附录。无库表迁移。
**未验证**：真机窗口/托盘/第二屏/声音；真实 v1.4.1 备份。

## 2026-12-24 · macOS 打包改 Intel、文档按现状重整

**决策**（业务方要求）：macOS 产物由通用二进制改为 x86_64，构建机 `macos-15-intel`。
**文档**：根与各模块 `AGENTS.md` 由按轮次追加改为现状描述；新增模块 `README.md` 与 `docs/README.md`；根 `README.md` 增加文档索引。
**未验证**：macOS / Windows / Linux 包的真机安装与运行。

## 2026-12-25 · 第二轮实机反馈（分支 fix/field-test-round3，版本 0.2.2）

**问题与原因**：指定中奖人不生效——不在名单池或被重复策略排除时抽取静默跳过；收起预览这类改动还需保证舞台卸载后仍能继续抽取。
**完成**：内定可达性校验；轮次信息/名额开关；预览与菜单可收起；投屏按钮改名并加说明；现场模式悬浮操作条；新大转盘；向导必填拦截；文档与测试用例同步。
**自检**：见本轮 PR（Rust、前端单测、端到端、截图）。
**未验证**：真机投影、转盘在投影仪上的观感与流畅度。

## 2026-12-25 · 抽奖品玩法与现场清晰度（分支 feat/prize-draw-and-clarity，版本 0.3.0）

**决策**（业务方）：增加抽奖品玩法（含空签）；转盘过渡取默认方案；新建轮次只能从未建过轮次的奖项中选；其余按建议。
**完成**：迁移 V5 与 `repo::game`；一奖一轮；默认投第二屏幕；大屏草稿不抢屏、作废说明、累计名单、全场榜单、短公示码；阻尼转盘、九宫格、老虎机、真实姓名滚动；操作按钮合并去重。
**过程中发现并修复**：抽奖品容器轮次无名单快照会让复算报错（改按签复算）；九宫格交替摆放与真实概率不符（改按比例分格）；现场模式空格快捷键会拦截输入框。
**自检**：见本轮 PR。
**未验证**：真机第二屏/拔线/声音/投影观感（PV-71…74）。

## 2026-12-25 · 内定呈现、向导收尾步骤、临时来人登记、全项目清理（分支 refactor/guide-register-audit，版本 0.3.1）

**原因**：业务方反馈——内定不应写在观众能看到的列表里；核验与回看应进引导；“现场登记”新用户不理解；要求清除多余、废弃、重复内容。
**变更控制（§5.3）**：见设计文档末尾 0.3.1 附录。无库表迁移。
**发现并修复**：“数据浏览”只要运维权限即可看到内定规则表（绕过 `strategy:fixed`）；核验结果“已于核销”缺时间；向导十步在小窗口溢出。
**清理**：删除无界面入口的命令、预览窗口残留、未用函数/常量/依赖；合并理由弹窗、报告导出、模式与状态常量、错误构造函数；文档合并按版本堆叠的附录。
**待业务决定**：`participant_sort` / `activity_prize_sort` 无界面入口。
**未验证**：真机。

## 2026-12-26 · 0.4.0：引导向导补齐、缺项与重复项清理（开工记录）
- 依据：业务方回复“内定保留；拖拽排序补界面；核对缺项与重复项，能傻瓜式并入向导就并入，否则删除”。
- 清单见设计文档附录“0.4.0 变更控制”。库结构不变（仍为 V5）。
- 发现并一并修复：Tauri 默认接管拖放，Windows 上页面内拖拽与“拖文件导入”会失效（未在真机复现过，依据 Tauri 配置说明）。
- 新增命令 `activity_pool_add_type`；`participant_sort` 改为只在传入行原位置间重排（此前会把当前页编号为 1..n，分页下打乱顺序）。
- 使用说明 `HELP_VERSION` 6；版本 0.4.0。
