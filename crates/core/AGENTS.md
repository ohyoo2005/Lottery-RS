# crates/core · 领域层

**职责**：错误码、常量/枚举、状态机（活动 §9.1 / 轮次 §9.2 / 领奖 §9.3）、抽奖引擎（commit-reveal，§9.4）、审计哈希链（§13.4）、样式 Schema 与三层解析（§17.2.3）、权限码与继承规则（§12.2）。

## 硬约束
- **零依赖 Tauri / rusqlite**；需要持久化时定义 trait，由 `repo` 实现。
- 生产代码禁止 `unwrap/expect/panic`（workspace lint 已 `deny`）。
- 抽奖随机：仅 `getrandom` → `ChaCha20Rng`（`rand` crate）；种子 32 字节；`seed_hash = SHA256("commit-v1" || seed || round_id)`。
- `ErrorCode` 是错误码**唯一权威源**：新增码要在 `error_codes!` 宏里同时写中文文案（含下一步）；测试会校验唯一性/中文/句号。

## 现状（M0）
已有：`error.rs`、`constants.rs`、`audit.rs`（哈希链）、`permission.rs`（53 码 + 继承 + `effective_permissions` + 内置角色）、`password.rs`（argon2id、策略、初始密码生成）、`crypto.rs`（AES-256-GCM 手机号、掩码、主密钥、恢复码）、`keystore.rs`（`KeyStore` trait）、`session.rs`（令牌与锁定纯逻辑）。
M2 新增：`roster`（名单校验/敏感词/头像）、`xlsx`（Excel 读写，防公式注入）、`settings`（设置键白名单与校验）、`activity`（活动状态机 §9.1 与活动/奖项/策略校验）、`sanitize`（HTML 白名单清洗）、`permission_label`（权限中文名，新增权限码必须同时补）。
待做：轮次状态机 §9.2 / 领奖状态机 §9.3、抽奖引擎、样式 Schema。

**前端常量单源**：改了 `ErrorCode` / 权限码 / `constants.rs` 后必须运行 `cargo run -p lottery-core --example gen_constants` 并提交 `ui/src/gen/`；CI 以 `--check` 校验 diff = 0。
**随机数**：一切随机只用 `crypto::random_bytes` / `random_below`（`getrandom`），不得引入 `rand::thread_rng`（红线 T1）。

## 测试
目标行覆盖 ≥ 85%（NFR-08）。状态机迁移表全路径、重复中奖策略矩阵、权重展开必须覆盖；公平性统计测试（χ²）进 CI（设计文档 §19.2）。

M3 新增：`draw`（轮次状态机、commit-reveal 哈希、确定性抽取 `pick`、领奖码）。抽取算法变更必须升 `ALGO_VER`，否则历史轮次无法复算。

M4 新增：`crypto::{seal_backup, open_backup}`（备份文件格式 `LRSBK1`，改格式须升魔数并保持旧版可读）；`backup:restore` 不可继承，改权限表须重跑 `gen_constants`。

M5 新增：`crypto::legacy_decrypt_phone` 仅供迁移使用，禁止用于新数据。

## PV 加固轮新增（2026-12-23）
- `style`：大屏样式 Schema/预设/对比度校验的唯一权威（`validate`/`resolve`）。
- `draw::member_hash` 为 pool-v2（`id|weight`，不含工号/姓名），改动即破坏历史复算，须新版本号。
- `crypto`：`seal_secret/open_secret`（种子封存）、`legacy_decrypt_phone`（PBKDF2，迁移用）。
- `password`：`Policy`/`validate_with`；`settings` 新增 `data.backup_mirror_dir`、`security.pwd_*`。
- `gen_constants` 同时输出 `PERMISSION_LABELS`；改权限必须重新生成并提交 `ui/src/gen/`。

## 实机反馈轮（2026-12-24）
- `roster::{FORBIDDEN_TEXT_CHARS, has_forbidden_chars, is_valid_staff_no}` 是文本输入口径的权威，前端 `validators.ts` 须一致。
- `settings` 新增 `display.sfx_enabled`、`display.sfx_theme`。
- `crypto::legacy_derive_key`：批量迁移只派生一次密钥。
