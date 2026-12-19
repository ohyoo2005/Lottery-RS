# crates/core · 领域层

**职责**：错误码、常量/枚举、状态机（活动 §9.1 / 轮次 §9.2 / 领奖 §9.3）、抽奖引擎（commit-reveal，§9.4）、审计哈希链（§13.4）、样式 Schema 与三层解析（§17.2.3）、权限码与继承规则（§12.2）。

## 硬约束
- **零依赖 Tauri / rusqlite**；需要持久化时定义 trait，由 `repo` 实现。
- 生产代码禁止 `unwrap/expect/panic`（workspace lint 已 `deny`）。
- 抽奖随机：仅 `getrandom` → `ChaCha20Rng`（`rand` crate）；种子 32 字节；`seed_hash = SHA256("commit-v1" || seed || round_id)`。
- `ErrorCode` 是错误码**唯一权威源**：新增码要在 `error_codes!` 宏里同时写中文文案（含下一步）；测试会校验唯一性/中文/句号。

## 现状（M0）
已有：`error.rs`（§11.2 全量）、`constants.rs`（§12.5）、`audit.rs`（哈希链纯函数）、`permission.rs`（53 码+继承+内置角色）、`password.rs`（argon2id+策略）。
待做：业务枚举（§12.4）、build.rs 生成 `ui/src/gen/constants.json`、手机号加解密与掩码、会话/锁定逻辑、状态机、抽奖引擎。

## 测试
目标行覆盖 ≥ 85%（NFR-08）。状态机迁移表全路径、重复中奖策略矩阵、权重展开必须覆盖；公平性统计测试（χ²）进 CI（设计文档 §19.2）。
