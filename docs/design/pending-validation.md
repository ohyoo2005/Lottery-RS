# 待业务验证清单

> 用途：开发过程中遇到的**业务存疑项**不阻塞开发，先按最保守方式落地并登记于此；**整个项目开发完成后**，由业务方对照本清单逐项回溯验证（确认 / 调整），调整走变更控制（设计文档 §5.3）。
> 状态：`待验证` → `已确认` / `已调整（见 worklog 日期）`。

| ID | 事项 | 当前落地方式 | 影响范围 | 状态 |
|----|------|--------------|----------|------|
| PV-01 | 页面级→按钮级权限继承映射（文档只给原则，未给映射表） | 仅 `*:manage` 与 `system:setting` 的无歧义配对继承；`lottery:control`、`activity:*` 不继承；7 个敏感码永不继承（`core::permission`） | RBAC、角色配置页 | 待验证（用户指示按最小权限） |
| PV-02 | operator 内置角色默认权限集 | 全部权限去掉：内定、审计链校验、重置/清除/恢复、明文导出、迁移、用户角色管理、菜单管理、系统设置、运维操作 | 内置角色 | 待验证（用户指示按最小权限） |
| PV-03 | `drawn_count` 由 DB 触发器维护（统计非作废记录；弃奖仍计入） | V1 两条触发器 | 轮次进度、名额口径 | 待验证 |
| PV-04 | 无专用码的通用 DB 错误映射到 E1008 | `repo::Error::code()` | 错误提示 | 待验证 |
| PV-05 | 弃奖（claim_status=2）仍占名额，补抽走“新补抽轮”而非复用名额 | 视图 `v_activity_prize_progress` 将 0/1/2 计入已占 | 名额口径、补抽流程（R1） | 待验证 |
| PV-06 | 登录锁定语义：连续失败 5 次锁 10 分钟；锁定生效时失败计数清零；成功登录清零 | `repo::auth` | 登录 | 待验证 |
| PV-07 | 首次运行：自动创建 `admin`，随机初始密码仅展示一次，强制首登改密；改密后旧会话全部失效并重建 | `repo::auth::bootstrap_admin` | 首次运行向导 | 待验证 |
| PV-08 | 权限不足提示直接显示权限码（尚无中文权限名称表） | `ipc` 权限守卫 | 错误文案（红线 U1 的完善项） | 已调整（2026-12-20 M2：`permission_label` 中文名表已补） |
| PV-09 | 前端常量由 `cargo run --example gen_constants` 生成（偏离设计文档 §12.1 的 build.rs 方案），CI 做 diff 校验 | `crates/core/examples/gen_constants.rs` | 构建流程 | 待验证 |
| PV-10 | keyring 条目账号用固定名 `master-key`（设计文档写“机器标识”）：避免机器改名后误触发恢复码流程 | `src-tauri/src/keystore.rs` | 密钥管理 | 待验证 |
| PV-11 | 首次运行机密（初始密码/恢复码）仅内存、确认前可重复读取；用户未登录就退出时，下次启动为 admin 重签发新初始密码（恢复码不重发） | `repo::auth::bootstrap_admin`、`ipc::boot` | 首次运行 | 待验证 |
| PV-12 | 启动期致命错误暂只写 stderr，Windows 发布版用户看不到；原生错误框与 D1 损坏自愈留到 M4 | `src-tauri/src/main.rs` `fatal()` | 异常处理 §11.3 | 待实现（M4） |
| PV-13 | 会话 12 小时绝对过期；管理端空闲锁屏 | `SESSION_TTL_MS`；M2 起前端 `useIdle` + 锁屏层（默认 30 分钟，可在“安全策略”调整，0=关闭；解锁=重新输入密码换发会话，页面状态保留，大屏不锁） | 登录会话 | 已调整（2026-12-21 M2）：设计文档写“本地口令解锁”，现用账号密码解锁，待确认 |
| PV-14 | 改密时旧密码校验失败不计入登录锁定次数 | `repo::auth::change_password` | 账号安全 | 待验证 |
| PV-15 | **V1 基线缺“活动名单池”表**，但 `activity_pool_copy`（R9）需要它。新增迁移 V2 `activity_member(activity_id, participant_id)`；冻结（M3）时由它固化为 `pool_snapshot/pool_member` | `V2__activity_member.sql` | 活动名单池、M3 冻结 | 待验证 |
| PV-16 | 归档权限：设计文档 §9.1 写 `activity:export`，权限清单里另有未使用的 `activity:archive`。现按专用码 `activity:archive` | `core::activity::Action::permission` | 活动归档 | 待验证 |
| PV-17 | 设置里“安全策略”的密码项（最小长度/大写/符号/有效期）仅存储与校验取值，**尚未接入** `password::validate_policy` 的强制执行 | `core::settings`、`core::password` | 密码策略 | 待实现（M4 前） |
| PV-18 | 结束活动时存在“开奖中/待确认”轮次：设计文档写 E4005（该码文案是“名额已满”，不贴切），现用 E1005 + 具体中文文案 | `repo::activity::set_status` | 活动状态机 | 待验证 |
| PV-19 | 回收站“30 天可恢复”：现**不做自动物理清除**（宁可不删），回收站页可手动彻底删除；恢复后状态一律为“正常”（原“禁抽”不保留）；`data.recycle_keep_days` 仅作提示项 | `repo::participant` | 名单回收站 | 待验证 |
| PV-20 | 名单导入采用**部分成功**语义：合法行入库，非法/冲突行汇总为错误行（并导出错误行 xlsx，手机号只回显掩码）；`dedupe`=文件内重复保留首行，`updateOnConflict`=库内同工号覆盖更新（不改状态；文件无手机号则保留原手机号）；回收站内的工号一律报错行 | `repo::participant::import` | 名单导入 E3002/E3003 | 待验证 |
| PV-21 | 活动样式配置 `style_config` 目前只做结构校验（JSON 对象 ≤64KB、≤8 层）；字段级 Schema 与三层优先级随 M3 样式系统 | `repo::activity::style_set` | 大屏样式 | 待实现（M3） |
| PV-22 | 文件下载用浏览器 `download`（Windows WebView2 可用，macOS 不保证），系统“另存为”对话框随 M4 加固；名单拖拽排序后端已有（`participant_sort`）、前端未做；头像/图标在前端压缩（≤64KB），后端只校验格式与大小 | `ui/src/utils/files.ts` | 导出、头像 | 待实现（M4） |
| PV-23 | 使用说明正文用 HTML 文本框编辑（保存时白名单清洗），不是所见即所得编辑器；内置 6 篇说明为本人撰写的 M2 范围内容，非旧版 17 篇 | `ui/src/pages/Help.tsx`、`repo::seed_defaults` | 帮助 | 待验证 |
| PV-24 | 策略约束：内定必须指定活动且有理由；内定人数 ≤ 奖项名额；同一人对同一奖项内定与禁奖互斥；“禁抽”人员不可被内定；全局规则仅限禁奖；解绑奖项会连带清除该活动下该奖项的规则（审计留痕）；内定/移除内定都写 `STRATEGY_FIXED_SET` 审计 | `repo::rule` | 策略、公平性披露 F3 | 待验证 |
| PV-25 | 奖项列表需要 `prize:manage`；仅有 `activity:edit` 的账号无法在“绑定奖项”里挑选奖项（内置 operator 两者都有） | `ipc::prep_cmds` | 权限设计 | 待验证 |
| PV-26 | “加入全部人员”会把“禁抽”人员也加入名单池（池内以标签显示），冻结快照（M3）时再按状态过滤 | `repo::activity::pool_add` | M3 冻结 | 待验证 |
| PV-27 | 敏感词不内置任何词库（需自行添加/导入）；命中范围=姓名/部门/标签；审计不记录敏感词本身 | `repo::support` | 名单敏感词检测 | 待验证 |

## 已决事项（留档）

| 日期 | 事项 | 结论 |
|------|------|------|
| 2026-12-20 | 确认码字母表长度 | 按实际字符串（30 字符 `ABCDEFHJKLMNPQRSTUVWXY23456789`），设计文档 §12.5 已勘误 |
| 2026-12-20 | `round_void` 前置态 | 以状态图为准：仅 `pending_confirm → voided`；设计文档 §9.2 迁移表已修订 |
