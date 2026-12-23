# crates/repo · 数据层

**职责**：SQLite 连接与 PRAGMA 基线（§8.1）、迁移器（§8.5）、各仓储实现（实现 `core` 定义的 trait）、在线备份 + sha256 + 可选 AES-GCM（§15.3）。

## 硬约束
- **T5**：库表变更只经迁移器。迁移文件放 `migrations/V{n}__name.sql`，**已发布的迁移永不修改**，只新增；迁移在事务内执行，失败整体回滚并阻断启动（E6002）。
- **T6**：所有 SQL 参数绑定，禁止字符串拼接（`PRAGMA user_version = N` 是唯一例外，因 PRAGMA 不支持绑定，且 N 来自受信 `u32` 常量）。
- **A1**：Rust 侧不得出现对 `audit_log` 的 UPDATE/DELETE；DB 触发器兜底。
- 抽奖事务必须 `BEGIN IMMEDIATE`（F4）；业务写与审计写同一事务（§13.4）。
- 错误转译：rusqlite/IO 错误转为 `CoreError`，**不得把 SQL/路径细节透传到上层**（§11.1）。

## 现状（M0）
已有：`db.rs`、`migrate.rs`、`migrations/V1__baseline.sql`（§8.3/§8.4 全量，**已冻结，勿改**）、`audit.rs`（追加/全链校验）、`seed.rs`（内置角色）、`error.rs`（错误码转译）、`open_and_migrate`。
新增：`auth.rs`（登录/会话/锁定/改密/首个管理员）、`keys.rs`（主密钥编排）。
M2 新增：`participant`/`prize`/`activity`/`rule`/`setting`/`support`/`seed_defaults`/`common`；迁移 **V2 `activity_member`**（V1 已冻结，缺表由 V2 补，见 PV-15）。
**写操作约定**：`common::begin`（IMMEDIATE 事务）+ `common::audit_tx`（同事务审计）；审计 detail 禁止含手机号明文与敏感词原文；repo 结构体直接 `Serialize/Deserialize`（camelCase）作为 ipc DTO。
待做：轮次/抽奖/领奖仓储、备份与自愈（§15.3）。

**认证约定**：业务失败（密码错、锁定）也要 COMMIT 失败计数与审计，只有基础设施错误才回滚；对外错误一律不区分“用户名不存在”与“密码错误”。

**审计写入约定**：`audit::append` 接收 `&Connection`，调用方必须在事务内传入 `&Transaction`，保证业务与审计同生共死。测试里故意 UPDATE/DELETE audit_log 的行须标注 `redline-ok`。

## 测试
用 `open_in_memory()`；迁移器先行；触发器测试（UPDATE/DELETE audit_log 必须 RAISE）见 §19.3。

M3 新增：`round`（四步开奖、抽取单事务、复算）。抽取只能在 `round::draw` 的一个 IMMEDIATE 事务内落库；改动抽取逻辑须同步 `replay`。

M4 新增：`win`（核销/弃奖/作废）、`auditq`、`report`、`backup`、`sys`。恢复/重置前必须先做保护性备份（A3）；`data_reset` 永不清审计；已发布迁移不得改；`round::quota_left` 是名额语义的唯一入口。

M5 新增：`pii`（匿名化/保留期清除，审计不记姓名）、`dbview`（白名单只读）、`legacy`（旧系统迁移，预检必须回滚，禁止半库迁移）、`chaos_tests`（崩溃矩阵）。

## PV 加固轮新增（2026-12-23）
- 迁移 **V3** 已发布（`activity.archived_at`、`sys_user.pwd_changed_at`），勿改。
- `users`：账号/角色管理（防越权、最后管理员/自身保护、仅从未活跃账号可删）。
- `auth`：策略读 `security.pwd_*`，登录时检查密码过期；系统生成密码用 `create_user_unchecked`。
- `round`：种子封存（`set_seed_key`）；`rule`：存在进行中轮次时内定/禁止规则不可改（E1005）。
- `sys::open_with_recovery`：无有效备份则建新空库降级；健康检查含“备份冗余”。
- `backup`：`mirror_copy` 冗余副本、unix 0600；`legacy`：`LegacyOpts` 与 `detected` 探测报告。
- `pii`：保留期以 `archived_at` 起算，匿名化同时清 `pool_member`；`participant` 审计不记姓名/工号。
- 测试：`chaos_tests` 含真实 SIGKILL 子进程；`lifecycle_tests` 为全链路闭环（建→抽→领/弃→补抽→归档→清除→复算）。

## 实机反馈轮（2026-12-24）
- 迁移 **V4 `media_asset`**；`media` 仓储校验大小与文件头，审计只记类型与字节数。
- `auth::verify_admin_password`：危险操作二次验证，与登录共用锁定计数。
- 测试读取 `docs/testdata/` 样例，改校验规则时同步 `scripts/gen_testdata.py`。
