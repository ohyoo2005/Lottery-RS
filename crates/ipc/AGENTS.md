# crates/ipc · 命令层

**职责**：参数校验 → 权限守卫 → 调 core → DTO 返回。命令全表见设计文档 §10.2，事件频道见 §10.3。

## 硬约束
- **禁止业务逻辑**，只做编排与转换。
- **T4**：出入参全部是 serde 纯 JSON；时间一律 epoch 毫秒整数。
- 统一包络：成功 `{"ok":true,"data":…}`；失败 `{"ok":false,"code":"E4002","msg":"…","detail":{…}}`；`msg` 必须含“下一步怎么办”（U1）。
- 命名 `域_动词` snake_case；除 `auth_login` 外全部要求会话令牌；写命令先过权限守卫。
- 命令 panic 由边界 `catch_unwind` 捕获并转 E6003，进程不崩（§11.3）。

## 现状（M0）
已有：`envelope.rs`、`guard.rs`（`authorize` 会话+权限守卫、`run` panic 兜底、`lock_db`）、`auth_cmds.rs`（A 组 auth_*）、`boot.rs`（启动编排、`key_recover`、一次性机密）。
M2 新增：`prep_cmds`（名单/奖项/活动/策略/设置/字典/敏感词/帮助，47 个命令；权限按 §10.2 逐条守卫；二进制 base64 进出）。新增命令须同步：`src-tauri/src/prep.rs` 转发 + `main.rs` handler 注册 + `ui/src/api/prep.ts`。
待做：轮次/抽奖/大屏/核验/审计/备份/运维组命令；事件广播。

**新增命令的固定写法**：`run(|| { let conn = lock_db(..)?; authorize(&conn, token, Access::Perm("x:y"), now)?; ...调 repo/core... })`。含机密的 DTO 必须手写 `Debug`。

## 测试
每条 API 至少 1 正常 + 1 权限拒绝（E1003）+ 1 会话失效（E1002）用例（§19.4）。

M3 新增：`round_cmds`。新增命令须同步 `src-tauri/src/round.rs`、`main.rs` handler、`ui/src/api/round.ts`。

M4 新增：`ops_cmds`（中奖/审计/备份/运维）。新增命令须同步 `src-tauri/src/ops.rs`、`main.rs` handler、`ui/src/api/ops.ts`；写盘类命令走 `disk_guard`（D2）。

M5 新增：`m5_cmds`（隐私/匿名化/数据浏览/迁移/关于）。新增命令同步 `src-tauri/src/m5.rs`、`main.rs`、`ui/src/api/m5.ts`。

## PV 加固轮新增（2026-12-23）
- `admin_cmds`：账号/角色命令（`user:manage/create/edit/reset/delete`、`role:view/manage`），创建/重置只返回一次性初始密码，禁止写日志。
- `AppState.alerts` + `push_alert`；`ops_cmds::auto_backup_if_stale`、`sys_alerts`、`sys_alerts_clear`。
- `m5_cmds`：`write_export`（私有权限）、`app_about` 流式 SHA-256、`migrate_from_v1` 带 `LegacyOpts` 与磁盘守卫；`round_cmds::disk_guard` 为公开函数，导入/迁移同样调用。
- `runlog`：运行日志（§13），只记事件名/错误码/实体 id；`guard` 自动记录命令错误码，审计摘要由壳层定时镜像。
- `Access::AnyPerm` 用于只读回看（`history_activities`、`round_list`、`round_winners`）：审计员可看不可改。

## 实机反馈轮（2026-12-24）
- `media_cmds`（`stage_assets_get` 免令牌；写需 `setting:edit`）、`diag`（`client_log` 免令牌且限量、`diag_export` 需 `ops:view`）。
- `ops_cmds::data_reset` 需 `AdminProof`。
