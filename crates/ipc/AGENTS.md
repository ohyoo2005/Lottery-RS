# crates/ipc · 命令层

**职责**：参数校验 → 权限守卫 → 调 core → DTO 返回。命令全表见设计文档 §10.2，事件频道见 §10.3。

## 硬约束
- **禁止业务逻辑**，只做编排与转换。
- **T4**：出入参全部是 serde 纯 JSON；时间一律 epoch 毫秒整数。
- 统一包络：成功 `{"ok":true,"data":…}`；失败 `{"ok":false,"code":"E4002","msg":"…","detail":{…}}`；`msg` 必须含“下一步怎么办”（U1）。
- 命名 `域_动词` snake_case；除 `auth_login` 外全部要求会话令牌；写命令先过权限守卫。
- 命令 panic 由边界 `catch_unwind` 捕获并转 E6003，进程不崩（§11.3）。

## 模块
| 文件 | 内容 |
|------|------|
| `envelope` / `guard` | 统一包络、会话与权限守卫、panic 兜底、锁库 |
| `boot` / `auth_cmds` | 启动编排、一次性机密、登录与改密 |
| `admin_cmds` | 账号与角色（不可越权；一次性初始密码禁写日志） |
| `prep_cmds` | 名单/奖项/活动/策略/设置/字典/敏感词/帮助 |
| `round_cmds` | 轮次、抽取、复算、大屏；`disk_guard` 供导入/迁移复用 |
| `ops_cmds` | 中奖核验、审计、备份恢复、重置（需 `AdminProof`）、告警 |
| `m5_cmds` | 隐私、匿名化、数据浏览、旧系统迁移、关于 |
| `media_cmds` / `diag` | 大屏素材（读免令牌、写需 `setting:edit`）；脚本错误上报（免令牌且限量）、诊断包（`ops:view`） |
| `runlog` | 运行日志，只记事件名/错误码/实体 id |

## 固定写法
`run(|| { let conn = lock_db(..)?; authorize(&conn, token, Access::Perm("x:y"), now)?; ...调 repo/core... })`。只读回看用 `Access::AnyPerm`。含机密的 DTO 手写 `Debug`。
新增命令须同步：`src-tauri/src/*.rs` 转发、`main.rs` 的 `generate_handler!`、`ui/src/api/*.ts`、`ui/e2e/mock.ts`（返回对象或数组时）。

## 测试
每条 API 至少覆盖正常、权限拒绝（E1003）、会话失效（E1002）（设计文档 §19.4）。
- `stage_view_set` 是唯一允许 `lottery:draw` 写设置的命令，只能改两个大屏显示开关。

- 0.3.0：`game_open/turn/close/void` 需 `lottery:draw`（开场与抽取另过磁盘守卫）；`game_latest/candidates`、`honor_roll` 需 `lottery:control`。
