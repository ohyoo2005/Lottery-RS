# crates/repo · 数据层

**职责**：SQLite 连接与 PRAGMA 基线（§8.1）、迁移器（§8.5）、各仓储实现（实现 `core` 定义的 trait）、在线备份 + sha256 + 可选 AES-GCM（§15.3）。

## 硬约束
- **T5**：库表变更只经迁移器。迁移文件放 `migrations/V{n}__name.sql`，**已发布的迁移永不修改**，只新增；迁移在事务内执行，失败整体回滚并阻断启动（E6002）。
- **T6**：所有 SQL 参数绑定，禁止字符串拼接（`PRAGMA user_version = N` 是唯一例外，因 PRAGMA 不支持绑定，且 N 来自受信 `u32` 常量）。
- **A1**：Rust 侧不得出现对 `audit_log` 的 UPDATE/DELETE；DB 触发器兜底。
- 抽奖事务必须 `BEGIN IMMEDIATE`（F4）；业务写与审计写同一事务（§13.4）。
- 错误转译：rusqlite/IO 错误转为 `CoreError`，**不得把 SQL/路径细节透传到上层**（§11.1）。

## 现状（M0）
已有：`db.rs`（PRAGMA 基线、open_path/open_in_memory）、`migrate.rs`（迁移器 + 三条行为测试）。
待做（M1）：`migrations/V1__baseline.sql`（设计文档 §8.3 全量 DDL + 视图 §8.4 + 审计触发器）、各仓储、备份。

## 测试
用 `open_in_memory()`；迁移器先行；触发器测试（UPDATE/DELETE audit_log 必须 RAISE）见 §19.3。
