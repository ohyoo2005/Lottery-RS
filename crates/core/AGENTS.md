# crates/core · 领域层

**职责**：错误码、常量/枚举、状态机（活动 §9.1 / 轮次 §9.2 / 领奖 §9.3）、抽奖引擎（commit-reveal，§9.4）、审计哈希链（§13.4）、样式 Schema 与三层解析（§17.2.3）、权限码与继承规则（§12.2）。

## 硬约束
- **零依赖 Tauri / rusqlite**；需要持久化时定义 trait，由 `repo` 实现。
- 生产代码禁止 `unwrap/expect/panic`（workspace lint 已 `deny`）。
- 抽奖随机：仅 `getrandom` → `ChaCha20Rng`（`rand` crate）；种子 32 字节；`seed_hash = SHA256("commit-v1" || seed || round_id)`。
- `ErrorCode` 是错误码**唯一权威源**：新增码要在 `error_codes!` 宏里同时写中文文案（含下一步）；测试会校验唯一性/中文/句号。

## 现状（M0）
已有：`error.rs`、`constants.rs`、`audit.rs`（哈希链）、`permission.rs`（53 码 + 继承 + `effective_permissions` + 内置角色）、`password.rs`（argon2id、策略、初始密码生成）、`crypto.rs`（AES-256-GCM 手机号、掩码、主密钥、恢复码）、`keystore.rs`（`KeyStore` trait）、`session.rs`（令牌与锁定纯逻辑）。
待做：业务枚举（§12.4）、状态机、抽奖引擎、样式 Schema。

**前端常量单源**：改了 `ErrorCode` / 权限码 / `constants.rs` 后必须运行 `cargo run -p lottery-core --example gen_constants` 并提交 `ui/src/gen/`；CI 以 `--check` 校验 diff = 0。
**随机数**：一切随机只用 `crypto::random_bytes` / `random_below`（`getrandom`），不得引入 `rand::thread_rng`（红线 T1）。

## 测试
目标行覆盖 ≥ 85%（NFR-08）。状态机迁移表全路径、重复中奖策略矩阵、权重展开必须覆盖；公平性统计测试（χ²）进 CI（设计文档 §19.2）。
