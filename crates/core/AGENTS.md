# crates/core · 领域层

**职责**：错误码、常量/枚举、状态机（活动 §9.1 / 轮次 §9.2 / 领奖 §9.3）、抽奖引擎（commit-reveal，§9.4）、审计哈希链（§13.4）、样式 Schema 与三层解析（§17.2.3）、权限码与继承规则（§12.2）。

## 硬约束
- **零依赖 Tauri / rusqlite**；需要持久化时定义 trait，由 `repo` 实现。
- 生产代码禁止 `unwrap/expect/panic`（workspace lint 已 `deny`）。
- 抽奖随机：仅 `getrandom` → `ChaCha20Rng`（`rand` crate）；种子 32 字节；`seed_hash = SHA256("commit-v1" || seed || round_id)`。
- `ErrorCode` 是错误码**唯一权威源**：新增码要在 `error_codes!` 宏里同时写中文文案（含下一步）；测试会校验唯一性/中文/句号。

## 模块
`error`（错误码）· `constants` · `permission`（53 个权限码、继承、内置角色、中文名）· `password` · `session`（令牌与锁定）· `crypto`（AES-256-GCM、掩码、主密钥、恢复码、备份封装、种子封存、旧系统解密）· `keystore`（trait）· `audit`（哈希链）· `activity`（活动状态机与校验）· `draw`（轮次状态机、commit-reveal、确定性抽取、抽奖品洗签 `shuffle_tickets`/`game_hash`（`GAME_ALGO_VER`）、领奖码）· `roster`（名单校验/敏感词/输入字符口径）· `xlsx`（防公式注入）· `settings`（键白名单与校验）· `style`（大屏样式 Schema/预设/对比度）· `sanitize`（HTML 白名单清洗）。

## 易错点
- 改 `ErrorCode` / 权限码 / 常量后运行 `cargo run -p lottery-core --example gen_constants` 并提交 `ui/src/gen/`。
- 一切随机只用 `crypto::random_bytes` / `random_below`（`getrandom`），不得引入 `rand::thread_rng`。
- 抽取算法变更须升 `ALGO_VER`；`draw::member_hash`（pool-v2）改动即破坏历史复算。
- 备份格式 `LRSBK1` 改动须升魔数并兼容旧版。
- `crypto::legacy_*` 仅供迁移使用。`backup:restore` 不可继承。
- `roster::FORBIDDEN_TEXT_CHARS` 等是输入口径权威，前端 `validators.ts` 须一致。

## 测试
行覆盖 ≥ 85%（CI 门禁）。状态机全路径、重复中奖策略、权重展开必须覆盖；χ² 公平性测试以 `--release -- --ignored` 运行。
