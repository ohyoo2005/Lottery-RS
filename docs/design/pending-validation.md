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
| PV-12 | 启动期致命错误暂只写 stderr，Windows 发布版用户看不到；原生错误框与 D1 损坏自愈留到 M4 | `src-tauri/src/main.rs` `fatal()` | 异常处理 §11.3 | 已解决（2026-12-23）：启动致命错误写 `startup-error.log` 并弹原生错误框；真机待点测 |
| PV-13 | 会话 12 小时绝对过期；管理端空闲锁屏 | `SESSION_TTL_MS`；M2 起前端 `useIdle` + 锁屏层（默认 30 分钟，可在“安全策略”调整，0=关闭；解锁=重新输入密码换发会话，页面状态保留，大屏不锁） | 登录会话 | 已调整（2026-12-21 M2）：设计文档写“本地口令解锁”，现用账号密码解锁，待确认 |
| PV-14 | 改密时旧密码校验失败不计入登录锁定次数 | `repo::auth::change_password` | 账号安全 | 待验证 |
| PV-15 | **V1 基线缺“活动名单池”表**，但 `activity_pool_copy`（R9）需要它。新增迁移 V2 `activity_member(activity_id, participant_id)`；冻结（M3）时由它固化为 `pool_snapshot/pool_member` | `V2__activity_member.sql` | 活动名单池、M3 冻结 | 待验证 |
| PV-16 | 归档权限：设计文档 §9.1 写 `activity:export`，权限清单里另有未使用的 `activity:archive`。现按专用码 `activity:archive` | `core::activity::Action::permission` | 活动归档 | 待验证 |
| PV-17 | 设置里“安全策略”的密码项（最小长度/大写/符号/有效期）仅存储与校验取值，**尚未接入** `password::validate_policy` 的强制执行 | `core::settings`、`core::password` | 密码策略 | 已解决（2026-12-23）：密码策略读 `security.pwd_*` 并在改密/创建时校验，有效期在登录时强制改密（V3 `pwd_changed_at`） |
| PV-18 | 结束活动时存在“开奖中/待确认”轮次：设计文档写 E4005（该码文案是“名额已满”，不贴切），现用 E1005 + 具体中文文案 | `repo::activity::set_status` | 活动状态机 | 待验证 |
| PV-19 | 回收站“30 天可恢复”：现**不做自动物理清除**（宁可不删），回收站页可手动彻底删除；恢复后状态一律为“正常”（原“禁抽”不保留）；`data.recycle_keep_days` 仅作提示项 | `repo::participant` | 名单回收站 | 待验证 |
| PV-20 | 名单导入采用**部分成功**语义：合法行入库，非法/冲突行汇总为错误行（并导出错误行 xlsx，手机号只回显掩码）；`dedupe`=文件内重复保留首行，`updateOnConflict`=库内同工号覆盖更新（不改状态；文件无手机号则保留原手机号）；回收站内的工号一律报错行 | `repo::participant::import` | 名单导入 E3002/E3003 | 待验证 |
| PV-21 | 活动样式配置 `style_config` 目前只做结构校验（JSON 对象 ≤64KB、≤8 层）；字段级 Schema 与三层优先级随 M3 样式系统 | `repo::activity::style_set` | 大屏样式 | 已解决（2026-12-23）：core `style` 模块字段级校验+预设+对比度≥3:1；仅需业务确认预设配色 |
| PV-22 | 文件下载用浏览器 `download`（Windows WebView2 可用，macOS 不保证），系统“另存为”对话框随 M4 加固；名单拖拽排序后端已有（`participant_sort`）、前端未做；头像/图标在前端压缩（≤64KB），后端只校验格式与大小 | `ui/src/utils/files.ts` | 导出、头像 | 已解决（2026-12-23）：原生另存为对话框（同 PV-43） |
| PV-23 | 使用说明正文用 HTML 文本框编辑（保存时白名单清洗），不是所见即所得编辑器；内置 6 篇说明为本人撰写的 M2 范围内容，非旧版 17 篇 | `ui/src/pages/Help.tsx`、`repo::seed_defaults` | 帮助 | 待验证 |
| PV-24 | 策略约束：内定必须指定活动且有理由；内定人数 ≤ 奖项名额；同一人对同一奖项内定与禁奖互斥；“禁抽”人员不可被内定；全局规则仅限禁奖；解绑奖项会连带清除该活动下该奖项的规则（审计留痕）；内定/移除内定都写 `STRATEGY_FIXED_SET` 审计 | `repo::rule` | 策略、公平性披露 F3 | 待验证 |
| PV-25 | 奖项列表需要 `prize:manage`；仅有 `activity:edit` 的账号无法在“绑定奖项”里挑选奖项（内置 operator 两者都有） | `ipc::prep_cmds` | 权限设计 | 待验证 |
| PV-26 | “加入全部人员”会把“禁抽”人员也加入名单池（池内以标签显示），冻结快照（M3）时再按状态过滤 | `repo::activity::pool_add` | M3 冻结 | 待验证 |
| PV-27 | 敏感词不内置任何词库（需自行添加/导入）；命中范围=姓名/部门/标签；审计不记录敏感词本身 | `repo::support` | 名单敏感词检测 | 待验证 |

| PV-28 | 抽取可复算的设计：每次抽取用 `SHA256("draw-v1"‖seed‖round_id‖draw_index)` 派生独立 ChaCha20 流；draw_event 载荷保存当次候选名单（id+权重）、候选哈希、内定名单、中奖 id；`fairness_verify` 据此逐次重放。2 万人池时单条事件载荷约 200KB | `core::draw`、`repo::round::draw/replay` | 公平性 F1、§11.5 | 待验证 |
| PV-29 | 样式系统本期为最小实现：活动 `style_config` 只认 background/textColor/accent（#RRGGBB）、title、showSeedHash，三层优先级在**前端** `display/style.ts` 解析（设计 §17.2 要求 Rust 侧统一解析），预设层暂为空；完整 Schema 与 Rust 侧解析留待样式编辑器 | `ui/src/display/style.ts` | §17.2.3、PV-21 | 已解决（2026-12-23）：同 PV-21，Rust 侧 Schema 为唯一权威，前端“大屏样式”页消费 |
| PV-30 | 轮后自动备份（§11.5）依赖 M4 备份模块，本期 `round_confirm` 不触发备份；备份落地后在 `src-tauri/src/round.rs` 事务外补调用 | `repo::round::confirm` | NFR-05 | 已解决（2026-12-22，M4）：`round_confirm` 后自动备份 |
| PV-31 | 未引入 lucky-canvas vendor：四种大屏模式（滚动/转盘/九宫格/老虎机）用 React+CSS 自实现，动画只用固定字符，不含名单；30fps/千人名单性能指标与 D5 降级未做实测（`simple` 属性已预留） | `ui/src/display/Stage.tsx` | §17.2、§19.6 | 已解决（2026-12-23）：大屏帧率 <24fps 自动切 D5 简化模式；真机帧率阈值待实测 |
| PV-32 | 大屏/预览窗口不持有令牌：管理端经 `display://cfg` 事件推送完整状态，大屏窗口就绪时发 `display://ready` 请求补发；窗口创建失败返回 E6003，前端提示改用内嵌预览（D8 单窗口模式的简化版） | `src-tauri/src/round.rs`、`ui/src/pages/Display.tsx` | §10.2-F、D8 | 待验证 |
| PV-33 | 冻结后被改为禁抽/回收站的人，抽取时仍会被剔除（事件里记录 excluded 数量）；冻结后新增的禁奖规则同样生效；冻结后新增内定规则会生效（内定读取活动当前规则，披露在事件里）。是否应在冻结后锁定策略请业务确认 | `repo::round::draw` | 公平性 F1/F3 | 已调整（2026-12-23）：冻结后（有进行中轮次时）禁止改动内定/禁止规则（E1005），状态改动仍在抽取时剔除 |
| PV-34 | 候选人数少于本批人数时一律报 E4003（不做“能抽几个抽几个”）；每批自动裁剪为奖项剩余名额；补抽轮批量取 min(请求, 剩余名额) 且重复策略继承原轮 | `repo::round` | §9.2 | 待验证 |
| PV-35 | 种子明文存于 `draw_round.seed`（本机 SQLite，未加密）；DTO 不含种子，轮次进入待确认后才通过 `fairness_verify` 公开。是否需用主密钥加密种子请评审 | `repo::round::freeze` | 红线 F1/T3 | 已调整（2026-12-23）：种子经主密钥 AES-256-GCM 封存；无密钥环时降级明文并在健康检查提示（见 PV-53） |
| PV-36 | 卡方检验目前在 core 单元测试内（单抽 20000 次/100 人池、批量入选 10000 次/50 人池，α=0.001），尚未接入 CI 的独立统计任务；`draw_event_list` 需 `record:view`，`fairness_verify` 仅需登录态 | `core::draw::tests` | §19.2 | 已解决（2026-12-23）：CI `quality` 任务以 release 执行 100 万人次卡方与抽奖性能预算 |
| PV-37 | `backup:restore` 设为不可继承（最小权限），不再由 `backup:manage` 继承；与设计继承表不一致，操作员默认无恢复权限 | `core::permission` | 用户指示（最小权限） | 待验证 |
| PV-38 | 弃奖名额语义：已弃奖记录仍占用名额；补抽轮（kind=1）可接管弃奖名额（`quota_left = 剩余 + 弃奖数`），普通轮仍按剩余 | `repo::round::quota_left` | PV-05 | 待验证 |
| PV-39 | 弃奖使用权限 `record:forfeit`（设计写作 claim+void）；作废可作用于待领/已领/已弃，并释放名额 | `ipc::ops_cmds`、`repo::win` | §10 | 待验证 |
| PV-40 | `data_reset` 的 `logs` 范围被拒绝（E5006，审计只增，A1）；`all` = 业务数据+名单库+奖项库，审计日志始终保留；重置前强制自动备份（A3） | `repo::sys::data_reset` | A1/A3 | 待验证 |
| PV-41 | D1 自动恢复仅从未加密备份按文件名时间戳选最新有效者；迁移失败/库版本更新（E6002/E5002）不自愈直接阻断启动；无备份报 E5005；只读安全模式未实现 | `repo::sys::open_with_recovery` | D1 | 已调整（2026-12-23）：无任何可用备份时降级为新空库并在界面红色提示，核心业务不被阻断（见 PV-57） |
| PV-42 | 恢复用 SQLite Backup API 覆盖当前库：用户/会话/主密钥包裹随备份回退，恢复后前端须重新登录；默认同机恢复假设（跨机需同一密钥环） | `repo::backup::restore` | §11 | 待真机验证 |
| PV-43 | 备份目录固定为 `<app_data_dir>/backups`；外部路径（U 盘）以文本输入，无原生文件对话框（同 PV-22） | `ipc::ops_cmds`、`ui/pages/Ops.tsx` | NFR-05 | 已解决（2026-12-23）：新增原生目录选择/另存为；备份冗余目录 `data.backup_mirror_dir`（见 PV-55） |
| PV-44 | D12 时钟检查仅为健康检查项（与最新审计时间比较，容差 5 分钟），无单调计数器；D2 磁盘守卫目前只用于冻结/抽取/备份，未覆盖导入等写入 | `repo::sys::health`、`ipc::round_cmds` | D2/D12 | 已解决（2026-12-23）：导入与迁移落库前均走磁盘守卫（D2）；D12 仍为健康检查项 |
| PV-45 | 轮后自动备份在 Tauri 壳事务外执行，失败发 `system://degraded`（前端尚未全局订阅展示，仅健康检查可见）；启动/每日备份失败仅 eprintln（PV-30 已解决） | `src-tauri/src/round.rs`、`main.rs` | D10 | 已解决（2026-12-23）：降级事件+登录期告警队列（`sys_alerts`）全局横幅；每 30 分钟检查过期自动备份 |
| PV-46 | 公平性报告 HTML、台账 xlsx、审计导出（≤5 万行）、扫码枪录入、备份/恢复/重置交互均未在真机点测；Windows/macOS 密钥环、混沌演练 D1–D12（§19.7）、kill -9 崩溃矩阵、性能未跑；PIPL 功能（隐私告知/留存清理/匿名化）、`ops_data_browse`/`ops_db_stats`、帮助页构建哈希未做；D11 恢复向导仍为提示条（未做弹窗向导） | 全局 | §19.7、§21 | 待验证 |
| PV-47 | 隐私合规：匿名化把人员置为“禁抽”、工号改 `ANON-<id>`；保留期以活动 `updated_at` 近似归档时间（无独立归档时间列）；仅处理“不在任何未归档活动名单池”的成员；隐私声明在登录后首次弹出（非启动前，因无令牌无法写审计） | `repo::pii` | §15.4 | 已解决（2026-12-23）：V3 增 `archived_at`，保留期以归档时间起算（已有归档活动回填 updated_at） |
| PV-48 | 公平性复算快照（`pool_member`）与 `draw_event` 仍保留工号/姓名，否则 `member_hash` 无法复算；匿名化不触及快照，彻底清除需备份后“全部重置”。是否改为哈希化快照请评审 | `repo::pii`、`repo::round::verify` | F1 vs PIPL | 已调整（2026-12-23，用户同意）：快照改为 pool-v2 哈希（仅 id|weight，不含工号/姓名），匿名化连同 `pool_member` 一并清除后复算仍通过 |
| PV-49 | 旧系统迁移的备份 JSON 字段名（participants/prizes/records、employeeId/fixedPrizeId/excludedPrizeIds/sysStatus…）与手机号加密格式（PBKDF2-SHA256 10 万次 + 旧盐，`nonce‖密文‖tag`，盐取 `meta.salt`）均按设计文档推断；**必须用 v1.4.1 真实备份验证**。records 迁入后合成一个 `algo_ver=legacy-v1.4.1` 的已确认轮次，不可复算；旧 users/settings/logs/dicts/help 暂未迁移（需用户重建账号） | `repo::legacy`、`core::crypto::legacy_decrypt_phone` | §21 | 已处理（2026-12-23）：迁移工具新增探测报告 `detected` 与盐/迭代次数覆盖项；需用户提供真实 v1.4.1 备份做预检确认（见 worklog） |
| PV-50 | 数据浏览为只读白名单表（不含 sys_user/session/app_meta），隐藏 phone_enc/photo/icon/seed/payload 列；`draw_event.payload` 不展示 | `repo::dbview` | §10.2-L | 已确认（2026-12-23）：只读白名单与隐藏列保持不变 |
| PV-51 | 崩溃矩阵为“事务级”自动化模拟（丢弃连接），非真实 kill -9；D3–D9、D12 的硬件/系统类演练未自动化，见《运维手册》§7 | `repo::chaos_tests` | §19.7 | 已解决（2026-12-23）：新增真实 SIGKILL 子进程混沌测试（循环完整抽奖，重开后完整性/审计链/一致性断言）；D3–D9 硬件项仍待真机 |
| PV-52 | “关于”页 sha256 对当前可执行文件整体读入内存计算；便携版/安装版路径差异未实测 | `ipc::m5_cmds::app_about` | §15.5 | 已解决（2026-12-23）：改为 1MiB 分块流式 SHA-256；安装版/便携版路径差异待真机 |
| PV-53 | 种子全局封存密钥：进程级 `set_seed_key`，启动时随主密钥装载；无密钥环（降级）时种子以 32 字节明文存储，读取按长度自动识别 | `repo::round`、`ipc::boot` | 公平性/商业秘密 | 待验证 |
| PV-54 | 新增用户/角色管理（原闭环缺口）：创建返回一次性初始密码；不可越权授权、不可删除/停用最后管理员与自身、内置角色不可改；仅从未活跃账号可删除 | `repo::users`、`ipc::admin_cmds`、UI“账号与角色”页 | 权限模型 | 待验证 |
| PV-55 | 备份冗余目录 `data.backup_mirror_dir`：每次备份后复制一份（失败只告警不阻断）；备份文件 unix 0600 权限；健康检查“备份冗余”项 | `repo::backup`、`repo::sys` | 数据资产保护 | 待验证 |
| PV-56 | 审计不再记录参与者姓名/工号（仅实体 id），避免匿名化后审计残留个人信息；批量清除审计只记 id | `repo::participant` | 隐私/可追溯 | 待验证 |
| PV-57 | 降级新空库兜底：库损坏且无任何有效备份时创建空库继续运行（旧损坏文件保留改名），RecoverNote 红色提示；风险：用户可能忽略提示 | `repo::sys::open_with_recovery` | 核心业务可用性 | 待验证 |
| PV-58 | 原生对话框能力（另存为/选目录/致命错误框）依赖 `tauri-plugin-dialog`；浏览器下载作回退；macOS/Linux 未实测 | `src-tauri::main`、`ui/utils/files` | 跨平台 | 待真机验证 |
| PV-59 | 安装包未做代码签名/公证（需购买 Windows 代码签名证书、Apple 开发者账号） | `release.yml` | 分发体验 | 待业务决策 |
| PV-60 | 设计 §19.5 的 Playwright 端到端冒烟未建（需模拟 Tauri IPC）；现以 repo/ipc 闭环测试覆盖业务链路，界面靠真机 UAT | `ui` | 界面回归 | 已解决（2026-12-24）：`ui/e2e/` 17 项，模拟 IPC，CI 执行；不覆盖真实数据库与窗口 |
| PV-61 | 运行日志（§13）只记事件名、错误码、实体 id，**不记错误文案与审计明细**（比设计样例更保守，保护业务内容） | `ipc::runlog` | 排障信息量 | 待验证 |
| PV-62 | 发版采用“草稿 Release”，由人工确认后发布（设计为打标签直接发布） | `release.yml` | 发版流程 | 待验证 |
| PV-63 | 前端脚本错误把**脱敏后的**错误文案写入运行日志（非 ASCII 删除、引号内容与长数字替换；业务错误文案不记）。较 PV-61 放宽，换取排障信息 | `ipc::diag`、`ui/utils/errors` | 实机反馈 14 | 待验证 |
| PV-64 | `stage_assets_get`、`client_log` 与窗口控制命令不要求令牌（大屏窗口无令牌；只含素材与显示开关，日志每次运行上限 500 条） | `ipc::media_cmds`、`ipc::diag`、`src-tauri::window` | 权限模型 | 待验证 |
| PV-65 | 点 X 弹确认框；2 秒内连点两次直接退出（界面失灵时兜底）；托盘创建失败时“最小化到托盘”退化为最小化 | `src-tauri::window` | 实机反馈 2 | 待真机验证 |
| PV-66 | 设置页移除“显示头像”开关（大屏中奖结果不带头像，开关无效果）；后端键保留 | `ui/pages/Settings` | 一致性 | 待验证 |
| PV-67 | 操作员内置角色不含 `system:setting`，但默认含子权限 `setting:edit`（历史行为），可改系统设置与大屏素材。按最小权限是否应收回请确认 | `core::permission` | 最小权限 | 待业务决策 |
| PV-68 | 文本字段禁用 `< > ; " ` \ { } =` 与控制字符，含这些符号的真实姓名/奖项名会被拒；旧系统迁移不做此校验（避免丢人） | `core::roster`、`repo::legacy` | 实机反馈 10 | 待验证 |
| PV-69 | 数据重置要求 `admin` 角色账号密码，失败与登录共用锁定计数 | `repo::auth::verify_admin_password` | 实机反馈 12 | 待验证 |
| PV-70 | 大屏窗口改为异步创建并移到第二屏全屏；Windows 实际行为与音频自动播放限制需真机确认 | `src-tauri::round`、`ui/display/sound` | 实机反馈 1 | 待真机验证 |

## 已决事项（留档）

| 日期 | 事项 | 结论 |
|------|------|------|
| 2026-12-23 | PV-48 隐私与复算冲突 | 用户同意改为哈希化快照（pool-v2），已实现 |
| 2026-12-23 | PV-49 迁移 | 不再扩展；仅提供探测/覆盖项，需用户提供真实 v1.4.1 备份预检 |
| 2026-12-20 | 确认码字母表长度 | 按实际字符串（30 字符 `ABCDEFHJKLMNPQRSTUVWXY23456789`），设计文档 §12.5 已勘误 |
| 2026-12-20 | `round_void` 前置态 | 以状态图为准：仅 `pending_confirm → voided`；设计文档 §9.2 迁移表已修订 |
