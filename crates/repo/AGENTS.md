# crates/repo · 数据层

**职责**：SQLite 连接与 PRAGMA 基线（§8.1）、迁移器（§8.5）、各仓储实现（实现 `core` 定义的 trait）、在线备份 + sha256 + 可选 AES-GCM（§15.3）。

## 硬约束
- **T5**：库表变更只经迁移器。迁移文件放 `migrations/V{n}__name.sql`，**已发布的迁移永不修改**，只新增；迁移在事务内执行，失败整体回滚并阻断启动（E6002）。
- **T6**：所有 SQL 参数绑定，禁止字符串拼接（`PRAGMA user_version = N` 是唯一例外，因 PRAGMA 不支持绑定，且 N 来自受信 `u32` 常量）。
- **A1**：Rust 侧不得出现对 `audit_log` 的 UPDATE/DELETE；DB 触发器兜底。
- 抽奖事务必须 `BEGIN IMMEDIATE`（F4）；业务写与审计写同一事务（§13.4）。
- 错误转译：rusqlite/IO 错误转为 `CoreError`，**不得把 SQL/路径细节透传到上层**（§11.1）。

## 模块
| 模块 | 内容 |
|------|------|
| `db` / `migrate` / `schema_tests` | 连接、PRAGMA、迁移器；`migrations/V1–V5` 均冻结 |
| `auth` / `users` / `seed` / `keys` | 登录与锁定、账号角色管理、内置角色（启动时同步权限）、主密钥编排 |
| `participant` / `prize` / `activity` / `rule` | 名单、奖项、活动与名单池、禁抽/内定（开奖进行中不可改） |
| `setting` / `support` / `seed_defaults` / `media` | 设置、字典/敏感词/帮助、内置数据与使用说明（`HELP_VERSION`）、大屏素材 |
| `round` | 冻结→开奖→抽取（单事务）→收束→确认（事务内自动复算）/作废/补抽、复算 |
| `game` | 抽奖品：开场/上场抽取/结束/作废/复算（迁移 V5 三张表）；中奖记录仍写 `win_record` |
| `win` / `report` / `auditq` / `audit` | 核销与弃奖、台账与公平性报告、审计查询与链校验 |
| `backup` / `sys` | 备份/镜像、自愈、健康检查、重置 |
| `pii` / `dbview` / `legacy` | 匿名化与保留期、只读数据浏览（不含抽奖规则表与内定列）、v1.4.1 迁移（预检必须回滚） |
| `chaos_tests` / `lifecycle_tests` | 崩溃矩阵（含真实 SIGKILL 子进程）、全链路闭环 |

## 约定
- 写操作：`common::begin`（IMMEDIATE）+ `common::audit_tx` 同事务；审计 detail 禁含个人信息。
- 名额语义只走 `round::quota_left`。抽取只在 `round::draw` 内落库，改抽取逻辑须同步 `replay`。
- 恢复/重置前先做保护性备份；`data_reset` 不清审计，有轮次开奖中/待确认时拒绝。
- 认证业务失败（密码错、锁定）也要 COMMIT 计数与审计；对外不区分“用户不存在”和“密码错误”。
- repo 结构体直接 `Serialize/Deserialize`（camelCase）作为 DTO；内定相关字段 `serde(skip)`，不下发界面。
- 参数/状态错误用 `common::invalid` / `common::conflict`，不要在模块里另写。
- 测试用 `open_in_memory()`；故意改 `audit_log` 的行标 `redline-ok`；`docs/testdata/` 样例被测试读取，改校验规则时同步 `scripts/gen_testdata.py`。
- 内定规则要求人员在 `activity_member`；`ensure_fixed_reachable` 在冻结与开始时拒绝抽不到的情况；本奖项已兑现的内定不再重复指定（`draw_event.fixedCandidates` 记录实际参与的名单，复算沿用）。
- 抽奖品算法变更须升 `GAME_ALGO_VER`；`game_hash` 改动即破坏历史复算。新增引用人员或轮次的表时，同步 `sys::data_reset` 与 `participant::purge`。
- `display_state` 不展示草稿轮次与容器轮次；候选姓名确定性抽样（不引入随机源）。`honor_roll` 只含已结束且未弃奖/作废的记录。
