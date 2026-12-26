# 企业年会抽奖系统 · Rust 重写版开发设计

> **目标系统**：Lottery-RS（Rust + SQLite + Tauri 2 桌面应用）
> **重写基线**：现有系统 v1.4.1（Vue 3 单文件版：18 个功能模块、225 个单元测试、全量 lucky-canvas 配置化、RBAC 按钮级权限）

**目录**

| 部分 | 章节 | 对应软件工程阶段 |
|------|------|------------------|
| 卷首（§0） | 使用说明 / S0–S6 阶段门禁 / 硬性红线 / 交付物定义 | 执行契约 |
| 第一部分（§1–§5） | 背景与痛点 / 联网调研·业务闭环差距 R1–R10 / 目标 / 干系人 / 需求矩阵 FR+NFR | 需求工程 S0–S1 |
| 第二部分（§6–§9） | 技术选型 / 总体架构 / **ER 图与建表 DDL、迁移机制** / 领域状态机 | 概要设计 S2 |
| 第三部分（§10–§17） | **API 列表全表** / **异常处理与错误码总表** / **常量与枚举** / **日志格式与审计哈希链** / **降级处理策略 D1–D12** / **数字资产保护** / 页面与交互·大陆习惯·兼容矩阵 / Ant Design 与 lucky-canvas **按需**集成规范 | 详细设计 S3 |
| 第四部分（§18–§19） | 工程结构与编码规范 / 测试策略（单测·公平性统计·混沌·UAT） | 编码与测试 S4–S5 |
| 第五部分（§20–§22） | 里程碑 M0–M5 / 旧系统迁移 / DoD 验收清单 | 交付 S6 |
| 附录 A/B/C | 历史教训→红线映射 / 联网调研与官方文档来源 / 术语表 | — |

---

## 0. 卷首 · 给执行代理的使用说明

### 0.1 本文档的性质

你不是在"改一个 Vue 项目"，而是在**从零重建一个桌面级抽奖系统**。本文档已替你完成：业务闭环差距调研、技术选型、数据库设计、API 设计、错误码规划、日志与审计设计、降级策略、UI 与交互规范、数字资产保护设计。你的职责是：

1. **按标准软件开发流程（S0–S6 阶段门禁制）执行**，不跳阶段、不省产出物；
2. **凡本文未规定的细节，先查官方文档**（Tauri 2 / rusqlite / Ant Design 5 / lucky-canvas 仓库），不要凭记忆臆造 API；
3. **凡本文明确规定的红线，一行代码都不许违反**（见 0.3）；
4. 每完成一个阶段，在 `worklog.md` 追加变更记录（含自检结果），再进入下一阶段。

### 0.2 执行总则：阶段门禁制

| 阶段 | 内容 | 必须产出 | 门禁（全部满足才可进入下一阶段） |
|------|------|----------|----------------------------------|
| S0 环境与骨架 | Rust workspace + Tauri 2 工程搭建、CI 脚本 | 可编译运行的白窗口应用；`cargo fmt/clippy/test` 全绿 | 工程结构符合 §18；clippy `-D warnings` 零告警 |
| S1 需求确认 | 需求矩阵逐条核对、不确定项决策并记录 | 需求决策清单（写入 worklog） | FR/NFR 逐条标注"确认/变更/删除"及理由 |
| S2 概要设计 | 架构、ER 图、API 契约、状态机冻结 | 设计冻结记录；`schema.sql` 评审版 | ER/API 与本文档一致或变更已记录 |
| S3 详细设计 | 降级、安全、页面流、样式系统 | 详细设计补充记录 | 与本文档第三部分逐节比对无遗漏 |
| S4 编码实现 | 按里程碑 M1–M5 实现 | 各里程碑代码 + 测试 + 模块 AGENTS.md | 每个里程碑门禁（§20）逐项通过 |
| S5 测试验收 | 单测/集成/统计/混沌/E2E/UAT 演练 | 测试报告 + DoD 勾选表（§22） | DoD 全绿；红线 grep 清单零命中 |
| S6 交付 | 打包、迁移演练、四册文档 | 安装包 + 迁移报告 + 文档集 | 现场 40 项 UAT 演练全过（§19.8） |

**执行节奏**：小步提交（Conventional Commits）、每个提交可编译、每完成一个功能先补测试再实现、文档与代码同 PR。

### 0.3 硬性红线（违反任意一条 = 立即返工）

**技术红线**

| # | 红线 | 背景教训 |
|---|------|----------|
| T1 | 禁止 `Math.random()` / 时间戳取模等一切非密码学随机源；抽奖只允许 `getrandom` OS 熵喂给 ChaCha20Rng（`rand` crate） | 旧系统以人工约定禁用，曾靠 Code Review 把守 |
| T2 | 业务数据只允许存 SQLite。前端禁止用 localStorage/sessionStorage 持久化任何业务数据（仅允许键白名单内的 UI 偏好） | 旧系统 IndexedDB 可被"清除浏览器数据"一键抹掉 |
| T3 | 密钥不落地源码、不写死常量。主密钥只存 OS keyring，派生密钥经 argon2id | 旧版 `DEFAULT_SALT='EnterpriseLottery2026'` 硬编码在前端源码 |
| T4 | IPC 边界只传纯 JSON DTO（`serde` 序列化产物），禁止把带代理/响应式语义的对象跨边界传递 | 旧版 DataCloneError 事故：Vue reactive Proxy 进 structuredClone 即崩 |
| T5 | 数据库变更只通过迁移器（`PRAGMA user_version` 递进），禁止运行时隐式改表；迁移失败必须阻断启动 | 旧 Dexie 迁移靠框架钩子，缺运行时守卫 |
| T6 | 所有 SQL 用参数绑定，禁止字符串拼接 SQL | — |

**数据资产红线**

| # | 红线 | 背景教训 |
|---|------|----------|
| A1 | `audit_log` 只增：Rust 侧不提供任何 UPDATE/DELETE 语句，DB 触发器兜底 RAISE(ABORT) | 旧系统仅代码约定 |
| A2 | 手机号明文生命周期最小化：仅导入解析瞬间与核验导出（需独立权限）时出现，落库必 AES-256-GCM，日志/界面/普通导出一律掩码 | — |
| A3 | 破坏性操作（清空、恢复备份、物理删除）必须二次确认（输入指定文本）+ 理由 + 审计，且恢复备份前自动做"恢复前备份" | 旧版系统重置前自动备份实践保留 |
| A4 | 每轮抽奖成功事务提交后、应用启动时、每日首次运行时自动备份；备份文件带 sha256 并可校验 | — |

**公平性红线**

| # | 红线 | 背景教训 |
|---|------|----------|
| F1 | 开奖前必须先冻结名单池（快照 + 成员哈希）并公示 `seed_hash`；开奖后种子可验证（commit-reveal） | 调研证实：名单池冻结与可追溯是消除质疑的关键 |
| F2 | 动画只是表演：中奖者在调用抽奖命令的事务中即已确定，动画时长/点击时机不得影响结果 | 业界共识，也是旧实现隐含语义，需显式化并写进帮助文档 |
| F3 | 内定（is_fixed）不得隐藏：设置需专用权限与理由，公平性报告必须披露，审计链不可清除 | 调研指出"私下改名单"是公信力最大杀手 |
| F4 | 同一时刻同一轮次只允许一个进行中的抽取事务（`BEGIN IMMEDIATE` 串行化），防止双击/双窗口双开产生超额中奖 | — |

**UI 红线**

| # | 红线 | 背景教训 |
|---|------|----------|
| U1 | 全站简体中文（含错误文案、日志事件名以外的用户可见文本）；错误提示必须包含"下一步怎么办" | — |
| U2 | 全局同一时刻只允许一个模态结果层；静默操作（自动备份）不打 toast | 旧版双弹窗 + 备份 toast 噪音事故 |
| U3 | 预览必须与正式大屏走同一渲染组件、同一样式解析管道、同一数据通道（仅数据源为 mock） | v1.4.1 主题预览无效事故（变量遮蔽/派生缺失/启动不应用三根因） |

### 0.4 交付物定义

| 交付物 | 说明 |
|--------|------|
| 安装包 | Windows x64（NSIS `.exe` 安装器 + 便携版 `.zip`）；macOS dmg 可选做 |
| 源码工程 | Cargo workspace + `ui/` 前端 + 全套 `AGENTS.md` 工程规范网 |
| 文档集 | 四册：《快速入门指南》（HR/行政）、《运维手册》（IT）、《代码维护指南》（工程师）、《解压必读》——沿用 v1.4.1 交付风格按新架构重写 |
| 迁移工具 | 内置命令：从 v1.4.1 数据备份 JSON / Excel 名单导入，产出迁移校验报告 |
| 公平性报告 | 应用内一键生成 HTML（算法说明、seed/seed_hash、池快照哈希、逐轮验证指南） |

---

# 第一部分 · 需求工程（S0–S1）

## 1. 背景与重写动机

### 1.1 现有系统现状（v1.4.1）

| 维度 | 事实 |
|------|------|
| 形态 | Vite 单文件 HTML（约 3.0MB），双击浏览器运行，零外部依赖 |
| 前端 | Vue 3 + TypeScript strict + Element Plus + Pinia + 自研 hash router |
| 数据 | Dexie.js / IndexedDB（`EnterpriseLotteryDB`，Schema v4，12 张表） |
| 功能 | 18 个管理模块 + 大屏：奖品、名单、现场登记、策略（7 种）、活动管理、中奖记录、中奖核验（确认码/扫码枪）、抽奖回看、用户/角色（47 权限码，页面级+按钮级继承）、字典、敏感词、操作日志、数据备份（AES-GCM + sha256）、系统设置、菜单管理、运维管理、使用说明（17 篇）、仪表盘（16 入口功能导航） |
| 抽奖 | 4 种模式（姓名滚动/大转盘/九宫格/老虎机）；lucky-canvas 全量属性后台配置化（活动级 styleConfig > 系统预设 > 内置默认 三层优先级） |
| 公平性 | crypto.getRandomValues；记录保存 randomSeed；内定二次确认；公平性 HTML 报告 |
| 安全 | 手机号 AES-GCM + 脱敏显示；PBKDF2(10000) 密码哈希；登录失败锁定；会话 30 分钟超时 |
| 质量 | vitest 225/225；vue-tsc 零错误 |

### 1.2 痛点清单（全部为 v1.4.1 实证，非推测）

| # | 痛点 | 实证 | 影响 |
|---|------|------|------|
| P1 | 业务数据寄生于浏览器 IndexedDB，"清除浏览器数据"即全量蒸发 | README 数据持久化章节明示风险 | 资产级：现场翻车不可恢复 |
| P2 | 单文件 3MB + 浏览器缓存顽固，升级分发靠"带版本号文件名"绕缓存 | v1.2.0 版本号文件名方案 | 运维负担 |
| P3 | 密码盐/密钥派生盐 `DEFAULT_SALT='EnterpriseLottery2026'` 硬编码在前端源码 | `src/utils/constants.ts` | 安全级：密钥形同公开 |
| P4 | 密码哈希 PBKDF2 10000 轮 + SHA-256，弱于现代基线 argon2id | README 安全特性 | 安全级 |
| P5 | "操作日志不可篡改"仅由代码约定保证，DB 层无强制 | README 明示"代码层面禁止 update/delete" | 审计级 |
| P6 | 每次抽奖直接查询 live 名单表，无冻结快照；事后无法证明"当时池子里是谁" | `useLottery.ts` 实现方式 | 公平级：可验证性断链 |
| P7 | 记录保存了 randomSeed，但无开奖前 seed_hash 预公示与内置复算验证工具，公众无法复核 | 有种子无验证链 | 公平级：commit-reveal 缺失 |
| P8 | `prize.remaining` 冗余列人工维护，多活动共享奖项时口径混乱 | `db/schema.ts` | 数据一致性 |
| P9 | 大屏/后台跨页同步靠 BroadcastChannel + 多标签页，标签误关/误刷新即断；靠 beforeunload 提示兜底 | DisplayView 实现 | 现场稳定性 |
| P10 | 只支持 Chromium 内核，其余浏览器弹窗拦截提示；现场电脑浏览器版本不可控 | browserCompat.ts 检测策略 | 部署兼容性 |

### 1.3 为什么是 Rust + SQLite + Tauri

- **资产落盘**：单文件 SQLite（WAL）成为真正的"数字资产文件"，可复制、可校验、可离线备份，摆脱浏览器存储生命周期（根除 P1/P2/P9）；
- **统一渲染基线**：Tauri 2 在 Windows 用 WebView2、macOS 用 WKWebView、Linux/国产系统用 WebKitGTK，现场无需再管用户装了什么浏览器（缓解 P10）；
- **密码学与随机**：OS 熵、argon2id、AES-256-GCM、keyring 全部在 Rust 侧系统级实现（根除 P3/P4）；
- **类型安全**：SQLite 触发器 + Rust 所有权 + serde DTO 让"只增审计""事务原子性"从约定变成机制（根除 P5/T4）；
- **体积**：无浏览器运行时依赖，安装包预期 10–15MB，冷启动快于 Electron 数倍。

## 2. 联网调研结论：业务闭环差距分析

> 本章为 2026-12 联网调研产出，来源见附录 B。调研目的：确认现有系统在"业务闭环"上还缺什么，避免重写只是技术平移。

### 2.1 业务闭环五阶段模型（本次重写的验收框架）

| 阶段 | 含义 | 关键动作 |
|------|------|----------|
| ① 筹备 | 开演前配置 | 建活动、导名单、配奖项与策略、配样式、预演 |
| ② 现场 | 抽奖执行 | 激活、冻结名单池、开奖、确认有效/作废 |
| ③ 领奖 | 中奖后兑现 | 核验身份、确认领取、弃奖处理、递补 |
| ④ 收尾 | 散场对账 | 名单公示、领奖台账、未领取留存、归档备份 |
| ⑤ 治理 | 全程贯穿 | 审计日志、公平性可验证、权限、数据资产保护 |

### 2.2 现有系统闭环映射（18 模块 × 五阶段）

| 模块 | ①筹备 | ②现场 | ③领奖 | ④收尾 | ⑤治理 |
|------|-------|-------|-------|-------|-------|
| 奖品管理 | 有 | 部分（remaining 口径弱） | — | — | 审计有 |
| 名单管理 | 有（Excel/敏感词/排序） | 有（禁抽标记） | — | 导出有 | 加密有 |
| 现场登记 | 有（嘉宾触屏登记） | 有 | — | — | — |
| 抽奖策略 | 有（7 种/预设/对比） | 有 | — | — | 内定有审计 |
| 活动管理 | 有（关联奖项+样式+有效期） | 有 | — | 名单导出有 | — |
| 中奖记录 | — | 作废有 | — | 导出/统计有 | 公平性报告有 |
| 中奖核验 | — | — | 有（确认码/扫码枪） | 核验统计有 | — |
| 抽奖回看 | — | 有（单场回放） | — | 对比有 | — |
| 操作日志 | — | — | — | — | 有（不可篡改靠约定） |
| 数据备份 | 有 | 每抽后静默 | — | 手动 | 加密+sha256 有 |
| 运维/菜单/字典/敏感词/帮助/用户/设置/仪表盘 | 支撑性 | 支撑性 | 支撑性 | 支撑性 | 支撑性 |

**结论**：①② 阶段成熟；③④ 阶段有零件无闭环；⑤ 阶段有机制缺强制。

### 2.3 未闭环点清单（R1–R10）

| # | 未闭环点 | 业务场景 | 调研依据 | 重写闭环方式 |
|---|----------|----------|----------|--------------|
| R1 | **弃奖 → 递补链路**：有"作废"，但没有"中奖人不在场/弃权 → 名额释放 → 补抽"的标准动作 | 奖叫三遍没人来 | Hi 现场文章：宣读三遍无人领取视为弃奖、当场重新抽取直至送出；华企号：取消中奖资格同时释放名额继续抽 | `win_forfeit` 置弃奖 + 名额自动回池 + 一键"补抽轮"（继承原奖项配置，公开操作） |
| R2 | **开奖四步流程**：现有"抽完即落库"，缺"准备(冻结) → 开奖 → 有效确认 → 作废不占名额"的现场节奏控制 | 主持人需要"准备→抽→确认"的仪式感与容错 | 手感互动白皮书：四步流程控制（准备/开奖/有效/作废，作废不占名额、重新入池） | 轮次状态机 §9.2：`draft→frozen→drawing→pending_confirm→finished/voided` |
| R3 | **名单池冻结快照**：抽奖时直接查活表，改名单无法追溯 | 抽前有人被"悄悄禁抽" | 可验证抽奖指南：抽前冻结名单池并快照，快照就是证据 | `pool_snapshot`/`pool_member` 快照表 + `member_hash` 公示 |
| R4 | **可验证公平闭环**：种子存了但未预公示、无复算工具 | 事后争议"有没有猫腻" | 可验证指南：公示规则、冻结名单、随机方法、记录四件套构成审计链 | commit-reveal：开奖前公示 `seed_hash`，开奖后种子进入公平性报告，内置"验证页"可复算 |
| R5 | **剩余名额权威口径**：`remaining` 冗余列人工维护 | 多轮并发/作废/弃奖时名额对不上 | 白皮书：剩余奖品统计实时准确、作废重新入池 | remaining 改为派生视图（按 win_record 非作废计数），杜绝脏写 |
| R6 | **内定管控**：内定存在但缺"必须披露"的产品级约束 | 公信力风险 | 华企号展示了"中奖率设置"类功能被滥用的风险；Hi 现场强调"别私下调整中奖名单" | 内定保留但：专用权限 + 理由必填 + 公平性报告强制披露 + 审计不可清除 |
| R7 | **散场对账台账**：无"未领取名单 / 发放方式 / 领取率"台账 | 散场核对不靠手记 | 云互动：结果与发放记录可追溯，散场核对不靠手记，第二天对账有据可查 | 领奖台账导出（状态/时间/核验人），未领取单独清单 |
| R8 | **备份多副本与自愈**：有单点备份，无损坏检测自愈与多副本策略 | 文件损坏/U 盘丢失 | 云互动现场要点：开场前把名单导出备份一份，断网时能顶上 | 启动 `integrity_check` + 损坏自动回滚最近有效备份 + 本地滚动 N 份 + 建议外置拷贝 |
| R9 | **多活动名单隔离**：participants 全局一份，两场活动名单互相污染 | 一年多场活动（年会+周年庆+团建） | 白皮书多活动配置实践 | 名单库全局 + 活动参与池（快照内绑定成员），支持"从上一场复制名单" |
| R10 | **运行环境兼容**：只认 Chromium，现场机器不受控 | 投影间电脑老旧 | 同类产品以客户端打包解决环境问题 | Tauri 系统级 WebView 基线 + 启动能力检测 + 降级（§14） |

**不纳入重写范围**（调研中同行有、但与本产品定位不符）：微信扫码参与、红包实时到账、公众号模板通知、在线多租户 SaaS、弹幕/留言上墙。理由：本系统定位为**离线单机现场抽奖**，外部网络依赖一律为非目标。

### 2.4 补齐后的完整业务闭环流程

```mermaid
flowchart LR
    subgraph PREP["① 筹备阶段"]
        A1["创建活动"] --> A2["导入/复制名单池"] --> A3["绑定奖项+策略+内定申报"] --> A4["样式与外观配置"] --> A5["预演（预览窗口走正式渲染链路）"]
    end
    subgraph LIVE["② 现场阶段"]
        B1["激活活动"] --> B2["冻结名单池，公示 seed_hash 与池人数"] --> B3["开奖（事务定人，动画表演）"] --> B4{"主持人确认"}
        B4 -- "作废（不占名额）" --> B3
        B4 -- "有效" --> B5["中奖落库+自动备份"]
    end
    subgraph CLAIM["③ 领奖阶段"]
        B5 --> C1["核验（确认码/工号/姓名）"] --> C2{"领取"}
        C2 -- "弃奖/不在场" --> C3["置弃奖+名额回池，可一键补抽轮"]
        C2 -- "领取" --> C4["核销完成"]
    end
    subgraph CLOSE["④ 收尾阶段"]
        C4 --> D1["公平性报告公示"] --> D2["领奖台账/未领取清单导出"] --> D3["活动归档+多副本备份"]
    end
    A5 -.-> B1
    C3 -.-> B2
    subgraph GOV["⑤ 治理（贯穿全程）"]
        E1["审计日志（只增+哈希链）"]
        E2["RBAC 按钮级权限"]
        E3["数据资产保护（加密/备份/软删除）"]
    end
```

## 3. 目标与非目标

**目标**

| # | 目标 |
|---|------|
| T1 | 业务功能对 v1.4.1 全量平移（18 模块 + 大屏 + 4 抽奖模式 + 全量样式配置化），零学习成本迁移 |
| T2 | 闭环 R1–R10 全部补齐（§2.3） |
| T3 | 数据资产文件化：单 SQLite + 可验证备份，断电/崩溃/误删可恢复 |
| T4 | 公平性可自证：commit-reveal + 池快照 + 内置验证页 |
| T5 | UI 按 Ant Design 规范重绘，交互符合中国大陆用户习惯，节庆红金视觉延续 |
| T6 | 离线运行：全程无网络依赖，无任何自动外联 |

**非目标**：多机协同/联网抽奖、微信生态集成、支付、移动 App、国际化（仅简体中文）、插件市场。

## 4. 干系人与角色

| 角色 | 人 | 使用阶段 | 关键诉求 |
|------|----|----------|----------|
| 超级管理员 | IT 负责人 | 全程 | 账号权限、系统重置、备份策略、审计 |
| 操作员 | 行政/HR | ①②③ | 快速配好、现场不卡壳、误操作可撤销 |
| 审计员 | 纪检/工会代表 | ⑤ | 看日志看结果，不能改任何数据 |
| 现场主持 | 主持人 | ② | 大屏好看、节奏可控（准备→开奖→确认） |
| 核验员 | 发放台人员 | ③ | 扫码枪快速核销、防重复领取 |

## 5. 需求矩阵

### 5.1 功能需求（FR）

| ID | 需求 | 来源 | 优先级 | 验收要点 |
|----|------|------|--------|----------|
| FR-01 | 登录认证：账号密码、首登强制改密、失败锁定、会话超时 | v1 平移 | Must | argon2id；锁定 5 次/10 分钟 |
| FR-02 | RBAC：页面级+按钮级权限、继承规则、菜单管理 | v1 平移 | Must | 47 权限码全量保留（§12.2） |
| FR-03 | 名单管理：CRUD、软删除回收站、Excel 导入导出、模板、错误行导出、拖拽排序、敏感词检测 | v1 平移+强化 | Must | Excel 解析在 Rust 侧（calamine） |
| FR-04 | 现场登记：嘉宾快速登记、触屏友好、连续登记 | v1 平移 | Must | 支持扫码枪自动提交 |
| FR-05 | 奖项管理：奖项库（全局）+ 活动奖项绑定（数量/顺序/解锁提示） | v1 重构（R5/R9） | Must | remaining 派生不落列 |
| FR-06 | 抽奖策略：7 种策略、预设模板、按参与者类型筛选 | v1 平移 | Must | 策略对比分析页保留 |
| FR-07 | 活动管理：多活动、状态机、归档、复制名单池 | v1 平移+R9 | Must | 状态迁移见 §9.1 |
| FR-08 | 轮次管理：创建/编辑/冻结/解冻/删除，四步开奖流程 | R2 | Must | 状态机 §9.2 |
| FR-09 | 名单池冻结快照：冻结时固化成员与权重、哈希公示 | R3/R4 | Must | 快照不可修改 |
| FR-10 | 抽奖执行：4 种模式、批量抽取、权重、重复中奖策略、禁抽/禁奖 | v1 平移 | Must | 事务原子性（§11.5） |
| FR-11 | commit-reveal 公平性：seed_hash 预公示、种子落库、验证页复算、公平性报告 | R4 | Must | 同种子同池可复现 |
| FR-12 | 中奖记录：筛选、统计、导出、公平性报告 | v1 平移 | Must | — |
| FR-13 | 作废与弃奖：轮次作废（不占名额）、中奖作废（释名额）、弃奖（释名额） | R1/R2 | Must | 全部需要理由+审计 |
| FR-14 | 补抽轮：基于弃奖/作废一键建补抽轮，继承配置并标注关联 | R1 | Should | 公开操作、报告披露 |
| FR-15 | 中奖核验：确认码/工号/姓名查询、扫码枪模式、核销、批量核销、核验统计 | v1 平移 | Must | 防重复领取 |
| FR-16 | 领奖台账：领取状态/时间/核验人导出，未领取单独清单 | R7 | Must | — |
| FR-17 | 抽奖回看：单场回放（事件流驱动）、多场对比 | v1 平移 | Should | draw_event 事件流 |
| FR-18 | 操作日志：审计链（只增+哈希链）、时间轴视图、导出、链完整性校验 | v1 强化（P5） | Must | 触发器+验证命令 |
| FR-19 | 数据备份：手动/自动（启动/每轮后/每日）、AES-GCM 可选加密、sha256、恢复（恢复前自动备份）、多副本保留策略、损坏自愈 | v1 强化（R8） | Must | 备份验证命令 |
| FR-20 | 系统设置：外观（3 主题+自定义主色派生）、大屏显示（背景/标题/音乐/元素显隐）、抽奖样式预设、安全策略、数据策略 | v1 平移 | Must | 主题机制见 §16.2（红线 U3） |
| FR-21 | 字典/敏感词/帮助文章管理 | v1 平移 | Must | 帮助富文本 sanitize |
| FR-22 | 运维管理：系统信息、健康检查（DB/磁盘/审计链/备份新鲜度）、数据浏览、系统重置 | v1 平移 | Must | 重置前自动备份 |
| FR-23 | 大屏：4 模式渲染、全屏、快捷键、音乐、防误触、元素显隐 | v1 平移 | Must | 与预览同链路（红线 U3） |
| FR-24 | 预览/预演：预览窗口与正式大屏同组件同数据管道 | v1 教训固化 | Must | E2E 锁定 |
| FR-25 | 首页引导：四组 16 入口功能导航 + 首次运行向导（四步） | v1.4.1 实践平移 | Should | 按 RBAC 过滤 |
| FR-26 | 迁移工具：v1.4.1 备份 JSON / Excel 导入 + 校验报告 | 新增 | Must | §21 |

### 5.2 非功能需求（NFR）

| ID | 需求 | 度量 |
|----|------|------|
| NFR-01 | 大屏流畅 | 千人名单滚动 ≥30fps（4K 目标 60fps）；转盘动画 4–6s 可配 |
| NFR-02 | 命令响应 | 常规命令 P95 ≤ 150ms；开奖事务（含落库）P95 ≤ 1s |
| NFR-03 | 冷启动 | 双击到登录页 ≤ 3s（SSD/主流办公机） |
| NFR-04 | 数据安全 | 手机号 AES-256-GCM；密码 argon2id；备份可选 AES-GCM；密钥 keyring |
| NFR-05 | 崩溃恢复 | kill -9 后重启：已提交轮次完好；进行中轮次明确提示人工裁决（确认/作废） |
| NFR-06 | 体积 | 安装包 ≤ 15MB；前端资源 gzip ≤ 900KB；antd 按需后其占比 ≤ 350KB gzip |
| NFR-07 | 兼容 | Windows 10 1809+/11 WebView2 ≥109（主）；macOS 12+；麒麟 V10/UOS WebKitGTK ≥2.40（次）；DPI 100–200% |
| NFR-08 | 可测试 | core crate 行覆盖 ≥ 85%；公平性统计测试进 CI |
| NFR-09 | 审计可靠 | 哈希链校验命令 100% 发现链断裂与篡改 |
| NFR-10 | 隐私合规 | 手机号默认掩码；导出明文需独立权限并留审计；活动归档可一键清除 PII（§15.6） |
| NFR-11 | 离线 | 全功能无网络运行；自动外联 = 0 |
| NFR-12 | 可维护 | 文档四册 + 模块 AGENTS.md + 迁移器 + worklog 惯例延续 |

### 5.3 变更控制

需求变更必须：在 worklog 记录决策（原因/影响/结论）→ 更新本矩阵版本号 → 回归测试清单追加受影响项。禁止"顺手改需求不落档"。

---

# 第二部分 · 概要设计（S2）

## 6. 技术选型

### 6.1 选型总表

| 层 | 选择 | 版本基线 | 用途与理由 | 替代方案（不选的原因） |
|----|------|----------|------------|------------------------|
| 应用框架 | **Tauri 2** | 2.x stable | Rust 后端 + 系统 WebView（Win: WebView2 / mac: WKWebView / Linux: WebKitGTK）；v2 的 capabilities 权限系统天然适合最小权限 | Electron（体积 100MB+，放弃）；纯 axum 浏览器方案（回到浏览器兼容泥潭，放弃） |
| 数据库 | **SQLite** via **rusqlite** | rusqlite 0.39（bundled 内嵌 SQLite 3.51.x） | 单文件资产、WAL、事务、触发器；`bundled` 特性免系统依赖（官方文档明确 bundled 适合"控制自己数据库的程序"） | SQLX/Postgres（需服务进程，违背离线单机）；redb（生态弱、无触发器） |
| 后端语言 | **Rust**（edition 2021，stable ≥1.75） | — | 内存安全 + 零运行时 + argon2/AES/keyring 系统级库 | — |
| 前端框架 | **React 18 + TypeScript 5（strict）** | — | antd 官方一等公民、ESM tree-shaking 成熟、Tauri 前端无关 | Vue + ant-design-vue（次选，若团队坚持 Vue 可整体平移本设计，样式规范不变） |
| UI 组件库 | **Ant Design 5**（**按需引入**） | 5.x | 设计规范完整、中文文档、ConfigProvider token 定制红金主题 | Element Plus（React 无版）；antd v4 + less 按需（已过时） |
| 抽奖转盘 | **lucky-canvas**（**纯 JS 核心包**） | 0.x 最新 | 只引 `LuckyWheel`/`LuckyGrid` 渲染核心所需 JS；**禁止安装 `@lucky-canvas/vue` / `@lucky-canvas/react` 整包** | 自研 canvas 转盘（工作量不划算） |
| 老虎机/姓名滚动 | 自研组件（React 重写） | — | 旧版即自研，逻辑直接移植；不引 GSAP，动画用 CSS/Web Animations API/rAF | GSAP（23KB gzip，可用 CSS 过渡替代，砍掉） |
| Excel | **calamine**（读）+ **rust_xlsxwriter**（写） | — | 导入导出全部在 Rust 侧，性能好且不把明文手机号暴露在前端内存 | SheetJS（前端解析，敏感字段暴露面大） |
| 密码哈希 | **argon2** crate（argon2id） | 0.5 | RFC 9106 推荐参数 m=19MiB,t=2,p=1 | PBKDF2（旧系统方案，弱于 argon2id） |
| 对称加密 | **aes-gcm** crate（AES-256-GCM） | 0.10 | 手机号字段、备份文件加密 | — |
| 随机 | **getrandom** + **rand**（StdRng=ChaCha12/20） | 0.2/0.8 | OS 熵做种子；抽奖复现依赖确定性流 | Math.random（红线 T1）；rand::random 直接单值（不利于复现） |
| 密钥存储 | **keyring** crate | 3.x | 主密钥存 Windows 凭据管理器/macOS 钥匙串/Linux Secret Service | 明文配置文件（红线 T3） |
| 日志 | **tracing** + tracing-subscriber(json) + tracing-appender | 0.1/0.2 | 结构化 JSON 日志 + 滚动文件 | log4rs；println |
| 序列化 | **serde** / serde_json | 1.x | IPC DTO、配置、审计 detail | — |
| 时间 | **chrono**（rusqlite chrono feature） | 0.4 | 统一"UTC 毫秒存储 + Asia/Shanghai 展示" | — |
| 构建 | cargo + Vite 5 + @tauri-apps/cli | — | `tauri build` 出 NSIS/便携包 | — |
| 测试 | cargo test + vitest + Playwright（冒烟） | — | 见 §19 | — |

### 6.2 关键选型详解

**6.2.1 rusqlite 使用基线**（与官方文档对齐）

- `rusqlite = { version = "0.39", features = ["bundled", "backup", "chrono", "functions"] }`；`bundled` 静态编译 SQLite，摆脱现场机器系统库版本；
- 连接策略：应用内单写连接（`Mutex<Connection>`）+ 读连接池（r2d2_sqlite 可选）；抽奖事务用 `BEGIN IMMEDIATE` 拿写锁（红线 F4）；
- PRAGMA 基线见 §8.1；备份用 rusqlite `backup` 特性（在线备份，不锁库）。

**6.2.2 Ant Design 按需引入规范**（详见 §17.1）

- 只允许 `import { Button } from 'antd'` 命名导入（ESM tree-shaking 生效），禁止 UMD 全量 `import antd from 'antd'`；
- antd 5 无独立 CSS 文件（CSS-in-JS）：生产用 `@ant-design/cssinjs` 静态样式提取，只产出所用组件的 CSS；
- locale 只引 `antd/locale/zh_CN` 与 `dayjs/locale/zh-cn`；
- 组件白名单制：新增组件须经体积评审（§17.1 表）。

**6.2.3 lucky-canvas 按需引入规范**（详见 §17.2）

- 官方多包结构：`lucky-canvas`（JS 核心）/ `@lucky-canvas/vue` / `@lucky-canvas/react` / `@lucky-canvas/mini` 等。**只允许引入 JS 核心中的 LuckyWheel（大转盘）与 LuckyGrid（九宫格）相关代码**；
- vendor 方式：把核心渲染代码固化到 `ui/src/vendor/lucky/`（记录上游版本与裁剪清单），不装框架壳；
- 配置 Schema 完整沿用旧版 `luckyStyle.ts` 已验证的类型体系与三层优先级（§17.2.3）。

### 6.3 体积与性能预算

| 项 | 预算 | 度量方式 |
|----|------|----------|
| 安装包（Win x64 NSIS） | ≤ 15MB | 产物统计 |
| 前端 JS（gzip） | ≤ 900KB，其中 antd ≤ 350KB | vite-bundle-visualizer 进 CI 报告 |
| lucky-canvas vendor | ≤ 60KB（min+gzip） | 同上 |
| 冷启动 | ≤ 3s | 目标机实测 |
| 内存常驻 | ≤ 300MB（千人大屏 + 粒子特效全开） | 任务管理器实测 |
| SQLite 库文件 | 万人大名单 ≤ 80MB | 导入实测 |

## 7. 总体架构

### 7.1 架构图

```mermaid
graph TD
    subgraph FRONT["前端层（WebView，React + antd 按需）"]
        W1["管理端窗口<br/>18 个后台页面 + 引导"]
        W2["大屏窗口<br/>4 模式渲染 / 全屏 / 快捷键"]
        W3["预览窗口<br/>与大屏同组件（红线 U3）"]
        LU["ui/src/vendor/lucky<br/>LuckyWheel / LuckyGrid（按需裁剪）"]
        W2 --> LU
        W3 --> LU
    end
    subgraph IPC["Tauri IPC 层（crates/ipc）"]
        CM["命令路由（§10 API 全表）"]
        EV["事件总线 draw://state, display://cfg, audit://appended"]
        GU["会话与权限守卫（47 权限码）"]
        DTO["DTO（serde，纯 JSON，红线 T4）"]
    end
    subgraph CORE["领域层（crates/core，框架无关，可单测）"]
        S1["staff 名单域"]
        S2["prize/activity 奖项活动域"]
        S3["round/draw 轮次抽奖域（commit-reveal）"]
        S4["claim 核验域"]
        S5["audit 审计域（哈希链）"]
        S6["backup 备份域"]
        S7["setting/config 配置域"]
    end
    subgraph REPO["数据层（crates/repo）"]
        DB[("SQLite 单文件<br/>journal_mode=WAL")]
        MIG["迁移器 user_version"]
        BK["在线备份 + sha256 + 可选 AES-GCM"]
    end
    subgraph SYS["系统服务"]
        KEY["keyring 主密钥 + 恢复码"]
        LOG["tracing JSON 日志滚动"]
        ENT["getrandom OS 熵 → ChaCha20Rng"]
        XLS["calamine / rust_xlsxwriter"]
    end
    W1 & W2 & W3 <--> CM
    CM <--> GU <--> DTO <--> CORE
    CORE --> REPO
    CORE --> SYS
    REPO --> DB
    EV -.->|广播| W1 & W2 & W3
    S3 --> ENT
    S5 --> LOG
    S6 --> BK
```

### 7.2 进程与窗口模型

| 项 | 设计 |
|----|------|
| 进程 | 1 个 Rust 主进程 + 系统 WebView 进程（Tauri 托管） |
| 主窗口 | 管理端（登录后进入）；关闭主窗口 = 退出应用（退出前自动备份 + 审计 LOGOUT） |
| 大屏窗口 | 从管理端一键打开；默认请求全屏；独立窗口不随管理端导航变化；大屏无操作 30 分钟不锁屏（区别于管理端锁屏策略） |
| 预览窗口 | `display_preview(payload)` 打开，与大屏同组件同数据管道，仅 `mock=true` 数据源与"预演中"角标 |
| 窗口间同步 | Tauri event 机制（替代旧版 BroadcastChannel）：状态变更由后端发 `draw://state`、`display://cfg`，前端订阅 |
| 托盘/快捷启动 | 可选：系统托盘"打开大屏/退出" |

### 7.3 模块依赖规则

- `core` 不依赖 Tauri、不依赖 rusqlite（通过 trait `Repo` 注入），保证可 `open_in_memory` 全速单测；
- `ipc` 只做：参数校验 → 权限守卫 → 调 core → DTO 返回；**禁止在 ipc 层写业务逻辑**；
- `ui` 不直接访问文件/网络，一切数据经 IPC 命令获取；
- 依赖方向单向：`ui → ipc → core → repo`，反向依赖 CI 检查（cargo-deny/自定义 lint）。

## 8. 数据库设计

### 8.1 SQLite 基线（连接建立时统一执行）

```sql
PRAGMA journal_mode = WAL;        -- 断电安全
PRAGMA synchronous = FULL;        -- 现场模式默认；运维页可查
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 3000;
PRAGMA trusted_schema = OFF;      -- 安全基线
-- 时间约定：全部 INTEGER unix epoch 毫秒（UTC 存储，展示层转 Asia/Shanghai）
```

### 8.2 ER 图

```mermaid
erDiagram
    ACTIVITY ||--o{ ACTIVITY_PRIZE : "绑定奖项"
    PRIZE ||--o{ ACTIVITY_PRIZE : "被绑定"
    ACTIVITY ||--o{ DRAW_ROUND : "包含轮次"
    ACTIVITY_PRIZE ||--o{ DRAW_ROUND : "轮次指定奖项"
    DRAW_ROUND ||--|| POOL_SNAPSHOT : "冻结快照"
    POOL_SNAPSHOT ||--o{ POOL_MEMBER : "固化成员"
    PARTICIPANT ||--o{ POOL_MEMBER : "进入快照"
    DRAW_ROUND ||--o{ WIN_RECORD : "产生中奖"
    PARTICIPANT ||--o{ WIN_RECORD : "中奖人"
    ACTIVITY_PRIZE ||--o{ WIN_RECORD : "占用名额"
    PRIZE ||--o{ STAFF_PRIZE_RULE : "内定/禁奖规则"
    PARTICIPANT ||--o{ STAFF_PRIZE_RULE : "规则主体"
    ROLE ||--o{ SYS_USER : "授予"
    SYS_USER ||--o{ SESSION : "登录"
    SYS_USER ||--o{ AUDIT_LOG : "操作"
    DRAW_ROUND ||--o{ DRAW_EVENT : "事件流(回看)"
    ACTIVITY {
        INTEGER id PK
        TEXT name
        INTEGER status
        INTEGER draw_mode
        TEXT style_config
    }
    PARTICIPANT {
        INTEGER id PK
        TEXT staff_no UK
        TEXT name
        TEXT department
        BLOB phone_enc
        TEXT phone_mask
        INTEGER weight
        INTEGER status
    }
    PRIZE {
        INTEGER id PK
        TEXT name
        INTEGER level
        BLOB icon
    }
    ACTIVITY_PRIZE {
        INTEGER id PK
        INTEGER activity_id FK
        INTEGER prize_id FK
        INTEGER total_qty
        INTEGER sort_order
    }
    DRAW_ROUND {
        INTEGER id PK
        INTEGER activity_id FK
        INTEGER ap_id FK
        INTEGER status
        BLOB seed
        TEXT seed_hash
        TEXT algo_ver
    }
    POOL_SNAPSHOT {
        INTEGER id PK
        INTEGER round_id FK
        TEXT member_hash
    }
    WIN_RECORD {
        INTEGER id PK
        INTEGER round_id FK
        INTEGER participant_id FK
        INTEGER seq
        INTEGER claim_status
        TEXT claim_code UK
        INTEGER is_fixed
    }
    AUDIT_LOG {
        INTEGER id PK
        INTEGER seq UK
        TEXT action
        TEXT prev_hash
        TEXT hash
    }
    SYS_USER {
        INTEGER id PK
        TEXT username UK
        TEXT password_hash
        INTEGER role_id FK
    }
```

> 图中仅标核心字段，完整列见 §8.3 DDL。辅助表：`setting`、`dict_item`、`sensitive_word`、`help_article`、`backup_record`、`app_meta` 与实体无外键关系。

### 8.3 建表 DDL（迁移器 v1 基线，逐表执行）

**participant（名单库，全局）**

```sql
CREATE TABLE participant (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  staff_no    TEXT    NOT NULL,
  name        TEXT    NOT NULL,
  department  TEXT    NOT NULL DEFAULT '',
  ptype       INTEGER NOT NULL DEFAULT 0,          -- 0 内部员工 1 外部嘉宾
  phone_enc   BLOB,                               -- AES-256-GCM: nonce(12)||cipher||tag(16)
  phone_mask  TEXT,                               -- 预生成掩码 138****5678，列表直读
  photo       BLOB,                               -- JPEG 压缩后 <= 64 KiB
  weight      INTEGER NOT NULL DEFAULT 1 CHECK (weight BETWEEN 1 AND 10),
  tags        TEXT    NOT NULL DEFAULT '[]',
  status      INTEGER NOT NULL DEFAULT 0,          -- 0 正常 1 禁抽 2 软删除(回收站)
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  UNIQUE(staff_no)
);
CREATE INDEX idx_participant_name   ON participant(name);
CREATE INDEX idx_participant_dept   ON participant(department);
CREATE INDEX idx_participant_status ON participant(status, sort_order);
```

**activity（活动）**

```sql
CREATE TABLE activity (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  name         TEXT    NOT NULL,
  description  TEXT    NOT NULL DEFAULT '',
  draw_mode    INTEGER NOT NULL DEFAULT 1,        -- 0 姓名滚动 1 大转盘 2 九宫格 3 老虎机
  style_config TEXT    NOT NULL DEFAULT '',        -- lucky-canvas 样式 JSON（Schema 见 §17.2.3）
  status       INTEGER NOT NULL DEFAULT 0,        -- 见 §9.1 状态机
  plan_start   INTEGER,
  plan_end     INTEGER,
  created_by   TEXT    NOT NULL,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);
CREATE INDEX idx_activity_status ON activity(status);
```

**prize（奖项库，全局）与 activity_prize（活动绑定）**

```sql
CREATE TABLE prize (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  name       TEXT    NOT NULL,
  level      INTEGER NOT NULL DEFAULT 0,          -- 奖项级别（dict: prize_level）
  icon       BLOB,
  remark     TEXT    NOT NULL DEFAULT '',
  is_enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE activity_prize (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  activity_id INTEGER NOT NULL REFERENCES activity(id),
  prize_id    INTEGER NOT NULL REFERENCES prize(id),
  total_qty   INTEGER NOT NULL CHECK (total_qty >= 0),
  sort_order  INTEGER NOT NULL DEFAULT 0,          -- 抽奖顺序（先抽小奖惯例由操作员排）
  unlock_hint TEXT    NOT NULL DEFAULT '',          -- 解锁条件提示语，大屏可展示
  UNIQUE(activity_id, prize_id)
);
```

**draw_round（轮次）与名单池快照**

```sql
CREATE TABLE draw_round (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  activity_id     INTEGER NOT NULL REFERENCES activity(id),
  ap_id           INTEGER NOT NULL REFERENCES activity_prize(id),
  name            TEXT    NOT NULL,
  kind            INTEGER NOT NULL DEFAULT 0,      -- 0 常规轮 1 补抽轮
  parent_round_id INTEGER REFERENCES draw_round(id), -- 补抽轮溯源
  status          INTEGER NOT NULL DEFAULT 0,      -- 见 §9.2 状态机
  repeat_policy   INTEGER NOT NULL DEFAULT 1,      -- 0 轮内唯一 1 活动内唯一 2 允许重复
  batch_size      INTEGER NOT NULL DEFAULT 1 CHECK (batch_size BETWEEN 1 AND 100),
  drawn_count     INTEGER NOT NULL DEFAULT 0,      -- 已确认有效人数（派生冗余，触发器维护）
  pool_snapshot_id INTEGER REFERENCES pool_snapshot(id),
  seed            BLOB,                             -- 32 字节 OS 熵（开奖前不可读出，防提前推算）
  seed_hash       TEXT,                             -- SHA256("commit-v1" || seed || round_id)，冻结时公示
  algo_ver        TEXT    NOT NULL DEFAULT 'v1-fisher-yates-chacha20',
  created_by      TEXT    NOT NULL,
  created_at      INTEGER NOT NULL,
  frozen_at       INTEGER,
  started_at      INTEGER,
  finished_at     INTEGER,
  voided_at       INTEGER,
  void_reason     TEXT
);
CREATE INDEX idx_round_activity ON draw_round(activity_id, status);

CREATE TABLE pool_snapshot (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  round_id    INTEGER NOT NULL UNIQUE REFERENCES draw_round(id),
  taken_at    INTEGER NOT NULL,
  member_hash TEXT    NOT NULL,                    -- SHA256(canonical(member rows))
  total       INTEGER NOT NULL
);

CREATE TABLE pool_member (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  snapshot_id    INTEGER NOT NULL REFERENCES pool_snapshot(id),
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  staff_no       TEXT    NOT NULL,                  -- 以下四列为快照定格值，事后改名/删除不影响
  name           TEXT    NOT NULL,
  department     TEXT    NOT NULL,
  weight         INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX idx_pool_member_snap ON pool_member(snapshot_id);
```

**win_record（中奖记录）**

```sql
CREATE TABLE win_record (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  round_id       INTEGER NOT NULL REFERENCES draw_round(id),
  activity_id    INTEGER NOT NULL REFERENCES activity(id),
  ap_id          INTEGER NOT NULL REFERENCES activity_prize(id),
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  prize_name     TEXT    NOT NULL,                  -- 快照定格值
  prize_level    INTEGER NOT NULL,
  staff_no       TEXT    NOT NULL,
  name           TEXT    NOT NULL,
  department     TEXT    NOT NULL,
  ptype          INTEGER NOT NULL,
  seq            INTEGER NOT NULL,                  -- 轮内序号
  draw_time       INTEGER NOT NULL,
  drawn_by        TEXT    NOT NULL,                  -- 操作员用户名
  claim_status    INTEGER NOT NULL DEFAULT 0,        -- 见 §9.3 状态机
  claim_code     TEXT    NOT NULL,                   -- 8 位确认码（去 I/O/0/1 字母表）
  claimed_at     INTEGER,
  claim_operator TEXT,
  forfeit_reason TEXT,
  void_reason    TEXT,
  is_fixed       INTEGER NOT NULL DEFAULT 0,         -- 1 内定（红线 F3：必须披露）
  created_at     INTEGER NOT NULL,
  UNIQUE(round_id, seq),
  UNIQUE(claim_code)
);
CREATE INDEX idx_win_activity ON win_record(activity_id, claim_status);
CREATE INDEX idx_win_participant ON win_record(participant_id);
```

**staff_prize_rule（内定/禁奖规则）**

```sql
CREATE TABLE staff_prize_rule (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  activity_id    INTEGER REFERENCES activity(id),   -- NULL = 全局规则
  prize_id       INTEGER NOT NULL REFERENCES prize(id),
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  rule_type      INTEGER NOT NULL,                   -- 1 内定 2 禁止中此奖
  reason         TEXT    NOT NULL DEFAULT '',        -- 内定必填理由（ipc 层校验）
  created_by     TEXT    NOT NULL,
  created_at     INTEGER NOT NULL,
  UNIQUE(activity_id, prize_id, participant_id, rule_type)
);
```

**RBAC：role / sys_user / session**

```sql
CREATE TABLE role (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  code        TEXT    NOT NULL UNIQUE,               -- admin / operator / auditor
  name        TEXT    NOT NULL,
  permissions TEXT    NOT NULL DEFAULT '[]',         -- JSON 数组（§12.2 权限码）
  remark      TEXT    NOT NULL DEFAULT '',
  is_system   INTEGER NOT NULL DEFAULT 0             -- 系统预置角色不可删
);

CREATE TABLE sys_user (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  username        TEXT    NOT NULL UNIQUE,
  display_name    TEXT    NOT NULL,
  password_hash   TEXT    NOT NULL,                  -- argon2id PHC 串
  role_id         INTEGER NOT NULL REFERENCES role(id),
  status          INTEGER NOT NULL DEFAULT 1,        -- 0 停用 1 正常
  must_change_pwd INTEGER NOT NULL DEFAULT 0,
  failed_attempts INTEGER NOT NULL DEFAULT 0,
  locked_until    INTEGER,
  last_login_at   INTEGER,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
);

CREATE TABLE session (
  token_hash TEXT    PRIMARY KEY,                    -- 会话令牌 SHA256（明文不落库）
  user_id    INTEGER NOT NULL REFERENCES sys_user(id),
  window_kind TEXT    NOT NULL DEFAULT 'admin',
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);
```

**审计与事件流**

```sql
CREATE TABLE audit_log (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  seq         INTEGER NOT NULL UNIQUE,               -- 审计链序号（独立于 id）
  ts          INTEGER NOT NULL,
  user_id     INTEGER,
  username    TEXT    NOT NULL,
  action      TEXT    NOT NULL,                       -- §12.3 动作枚举
  target_kind TEXT    NOT NULL DEFAULT '',
  target_id   TEXT    NOT NULL DEFAULT '',
  detail      TEXT    NOT NULL DEFAULT '{}',         -- JSON，禁止含明文手机号
  prev_hash   TEXT    NOT NULL,
  hash        TEXT    NOT NULL                       -- SHA256(prev_hash || LF || canonical_row)
);
CREATE TRIGGER audit_log_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'E5006: 审计日志只增，禁止修改'); END;
CREATE TRIGGER audit_log_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'E5006: 审计日志只增，禁止删除'); END;

CREATE TABLE draw_event (                            -- 抽奖回看事件流
  id       INTEGER PRIMARY KEY AUTOINCREMENT,
  round_id INTEGER NOT NULL REFERENCES draw_round(id),
  ts       INTEGER NOT NULL,
  actor    TEXT    NOT NULL,
  kind     TEXT    NOT NULL,                         -- round_frozen/draw_started/winner_revealed/round_confirmed/round_voided/...
  payload  TEXT    NOT NULL DEFAULT '{}'
);
CREATE INDEX idx_draw_event_round ON draw_event(round_id, ts);
```

**配置与支撑**

```sql
CREATE TABLE setting (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,                          -- JSON
  updated_by TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE dict_item (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  dtype      TEXT    NOT NULL,                       -- department / prize_level / tag ...
  code       TEXT    NOT NULL,
  name       TEXT    NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  is_enabled INTEGER NOT NULL DEFAULT 1,
  UNIQUE(dtype, code)
);

CREATE TABLE sensitive_word (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  word       TEXT    NOT NULL UNIQUE,
  category   INTEGER NOT NULL,                       -- 0 政治敏感 1 色情低俗 2 侮辱谩骂 3 自定义
  is_enabled INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE help_article (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  category   TEXT    NOT NULL,
  title      TEXT    NOT NULL,
  content    TEXT    NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  updated_by TEXT    NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE backup_record (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at    INTEGER NOT NULL,
  kind          INTEGER NOT NULL,                     -- 0 手动 1 启动 2 轮前 3 每日
  file_path     TEXT    NOT NULL,
  file_size     INTEGER NOT NULL,
  sha256        TEXT    NOT NULL,
  schema_version INTEGER NOT NULL,
  is_encrypted  INTEGER NOT NULL DEFAULT 0,
  rows_summary  TEXT    NOT NULL DEFAULT '{}',
  status        INTEGER NOT NULL DEFAULT 1,           -- 0 写失败 1 正常 2 已清理
  remark        TEXT    NOT NULL DEFAULT ''
);

CREATE TABLE app_meta ( key TEXT PRIMARY KEY, value TEXT NOT NULL );
-- 约定键：installed_at / app_version / audit_genesis_hash / last_integrity_check_at
```

### 8.4 派生视图（根除 P8 remaining 冗余）

```sql
CREATE VIEW v_activity_prize_progress AS
SELECT
  ap.id AS ap_id, ap.activity_id, ap.prize_id,
  ap.total_qty,
  COALESCE(w.valid_count, 0) AS drawn_qty,
  ap.total_qty - COALESCE(w.valid_count, 0) AS remaining_qty
FROM activity_prize ap
LEFT JOIN (
  SELECT ap_id, COUNT(*) AS valid_count
  FROM win_record
  WHERE claim_status IN (0, 1, 2)          -- 待领/已领/弃奖均视为"已占名额可追溯"，作废不占
  GROUP BY ap_id
) w ON w.ap_id = ap.id;
-- 弃奖名额回池：走 win_forfeit→round_redraw 流程时，新轮在原 total_qty 内补抽，
-- 递补后旧记录保留 claim_status=2 不删除（台账完整）。
```

> 备注：`drawn_count`（轮次表冗余列）仅由触发器在 win_record INSERT/作废时维护，健康检查含一致性比对（§FR-22）。

### 8.5 迁移机制

- 版本载体：`PRAGMA user_version`（整数递进），`schema_migrations` 不另建表，版本→SQL 文件映射写在 `repo/migrations/`；
- 规则：只增不改——已有迁移文件永不修改，新变更新增 `V{n}__xxx.sql`；迁移在事务中执行，失败整体回滚并**阻断启动**（E6002，红线 T5）；
- 演进示例：V1 基线（§8.3 全量）→ V2 起新增列/表/索引必须附 `migrate_from_v1` 数据回填 SQL；
- 与备份联动：备份文件记录 `schema_version`，恢复时版本高于当前程序须提示"备份来自更新版本"（E5002）。

## 9. 领域状态机

### 9.1 活动状态机

```mermaid
stateDiagram-v2
    [*] --> draft : 创建
    draft --> active : 激活（前置：至少1个奖项绑定）
    active --> paused : 暂停（临时中断）
    paused --> active : 恢复
    active --> completed : 结束（前置：无 drawing/pending_confirm 轮次）
    completed --> archived : 归档（触发归档检查单 §15.6）
    archived --> [*]
```

| 迁移 | 守卫 | 权限 | 审计动作 |
|------|------|------|----------|
| draft→active | 至少绑定 1 个奖项；名单池非空提示（不阻断） | activity:draw | ACTIVITY_STATUS_CHANGE |
| active→completed | 无进行中轮次，否则 E4005 | activity:draw | ACTIVITY_STATUS_CHANGE |
| completed→archived | 台账导出完成提示（可跳过） | activity:export | ACTIVITY_ARCHIVE |

### 9.2 轮次状态机（四步开奖，R2）

```mermaid
stateDiagram-v2
    [*] --> draft : 创建轮次
    draft --> frozen : round_freeze 冻结（生成池快照+种子+公示seed_hash）
    frozen --> draft : round_unfreeze 解冻（仅未开奖）
    frozen --> drawing : round_start 开奖开始
    drawing --> drawing : round_draw 批量抽取（直至名额）
    drawing --> pending_confirm : 名额满 / 提前收束
    pending_confirm --> finished : round_confirm 有效
    pending_confirm --> voided : round_void 作废（不占名额）
    finished --> [*]
    voided --> [*]
```

**状态迁移表**

| 当前态 | 事件 | 前置条件 | 迁移 | 失败错误码 |
|--------|------|----------|------|-----------|
| draft | freeze | 池内 ≥ batch_size；活动 active | frozen | E4002 名单池不足 / E4006 活动未激活 |
| frozen | unfreeze | drawn_count=0 | draft | E4004 非法迁移 |
| frozen | start | seed_hash 已生成 | drawing | E4004 |
| drawing | draw | 剩余名额>0；重复策略校验通过 | drawing | E4003 策略冲突 / E4005 名额已满 |
| drawing | finish | drawn_count>0 | pending_confirm | E4004 |
| pending_confirm | confirm | — | finished | E4004 |
| pending_confirm | void | 理由必填 | voided | E1001 缺理由 |

> **修订（2026-12-20，变更控制 §5.3）**：轮次作废**仅允许在 `pending_confirm` 态**执行（与状态图一致），原“任意非 voided 态均可作废”一行删除。轮次已 `finished` 后发现问题，只能逐条对中奖记录执行 `win_void`（`record:void` 权限 + 理由 + 审计），不得回退轮次状态。


### 9.3 中奖记录领奖状态机（R1/R7）

```mermaid
stateDiagram-v2
    [*] --> pending : 落库
    pending --> claimed : win_claim 核销
    pending --> forfeited : win_forfeit 弃奖（释名额，可补抽）
    pending --> voided : win_void 作废（理由必填，释名额）
    claimed --> voided : win_void 作废（需更高权限+理由）
    forfeited --> voided : win_void
    claimed --> [*]
    voided --> [*]
```

**业务规则**：`claimed` 可被作废（发现核错人），需 `record:void` 权限 + 理由 + 审计；`forfeited` 保留在台账中标记"弃奖"，未领取清单单独导出；重复核销返回 E4009。

### 9.4 抽奖执行时序（红线 F2 的机制表达）

```mermaid
sequenceDiagram
    participant U as 操作员(管理端)
    participant W as 大屏窗口
    participant I as IPC 层
    participant C as core::draw
    participant DB as SQLite(WAL)
    U->>I: round_freeze(round_id)
    I->>C: freeze()
    C->>DB: BEGIN IMMEDIATE 写 pool_snapshot + seed + seed_hash
    C-->>I: 冻结结果(池人数/member_hash/seed_hash)
    I-->>W: 事件 draw://state(frozen) 大屏公示
    U->>I: round_start → round_draw(batch)
    I->>C: execute(seed, pool, batch, policy)
    C->>DB: 事务: 状态校验→洗牌选人→写 win_record + draw_event
    C-->>I: winners[](已含 seq/claim_code)
    I-->>W: 事件 draw://winners(动画表演, 结果已定)
    U->>I: round_confirm 有效
    I->>DB: status=finished + 轮后自动备份 + 审计
```

---

# 第三部分 · 详细设计（S3）

## 10. API 列表（Tauri IPC 命令全表）

### 10.1 通用约定

| 项 | 约定 |
|----|------|
| 命名 | `域_动词`（snake_case），如 `round_freeze`；查询后缀 `_page`/`_list`/`_get` |
| 调用 | 前端 `invoke('round_draw', { roundId })`；参数 camelCase（serde rename 自动映射 snake_case 字段） |
| 统一响应 | 成功 `{"ok":true,"data":...}`；失败 `{"ok":false,"code":"E4002","msg":"名单池人数不足（剩余3人，本轮需5人）","detail":{...}}` |
| 错误文案 | `msg` 必须是"发生了什么 + 下一步怎么办"的中文句子（红线 U1） |
| 鉴权 | 除 `auth_login` 外全部要求会话令牌；写命令先过权限守卫（§12.2）再执行 |
| 幂等 | 下表标注；查询天然幂等；`round_draw` 由轮次状态机+`BEGIN IMMEDIATE` 保证不重复出奖 |
| DTO | 全部出入参为 serde 纯 JSON（红线 T4）；时间一律 epoch 毫秒整数 |

### 10.2 命令分组总表

**A. 认证与会话**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| auth_login | username, password, window_kind | user, permissions, must_change_pwd | 公开 | E2001/2002/2004 | 失败计数与锁定见 §11.2 |
| auth_logout | — | void | 登录态 | — | 审计 LOGOUT |
| auth_me | — | user, permissions | 登录态 | E1002 | 刷新/窗口恢复自检 |
| auth_change_password | old, new | void | 登录态 | E2003/2005 | 密码策略校验 §12.5 |

**B. 名单管理（participant）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| participant_page | keyword, department, ptype, status, page, size | 分页（含 phone_mask，不含明文） | participant:manage | — | 软删除默认隐藏 |
| participant_get | id | 记录 | participant:manage | E1004 | — |
| participant_upsert | 记录（phone 明文仅在本次请求） | id | participant:create 或 :edit | E3003 | 工号唯一校验 |
| participant_soft_delete | ids | count | participant:delete | E1004 | 进回收站，30 天可恢复 |
| participant_restore | ids | count | participant:delete | — | 审计 |
| participant_purge | ids, confirm_text("DELETE"), reason | count | participant:delete + system 确认 | E1006 | 物理删除，需二次确认（红线 A3） |
| participant_import | file_bytes, options{dedupe, update_on_conflict} | {inserted, updated, skipped, error_rows[], err_file} | participant:import | E3001–3004 | Rust calamine 解析；错误行导出回传 |
| participant_export | filter, mask_phone(默认 true), plain_phone(默认 false) | xlsx bytes | participant:export；明文另需 export:plain_phone | — | 明文导出强制审计（NFR-10） |
| participant_template | ptype | xlsx bytes | participant:import | — | 列：工号/姓名/部门/手机号/权重/标签 |
| participant_photo_set | id, file_bytes | void | participant:edit | E3006 | 压缩至 ≤64KB |
| participant_sort | ids 顺序数组 | void | participant:edit | — | 拖拽排序持久化 |

**C. 奖项与规则（prize / activity_prize / staff_prize_rule）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| prize_page | keyword, enabled | 分页 | prize:manage | — | — |
| prize_upsert | 奖项字段 | id | prize:create / :edit | E1001 | — |
| prize_delete | id | void | prize:delete | E1004/E1005 | 软删除；被活动引用时提示 |
| activity_prize_bind | activity_id, prize_id, total_qty, sort_order, unlock_hint | id | activity:edit | E1005 | UNIQUE 冲突提示 |
| activity_prize_unbind / sort | — | void | activity:edit | E1005 | 有有效中奖时禁解绑 |
| prize_rule_set | activity_id?, prize_id, participant_ids[], rule_type, reason | ids | strategy:fixed（内定）/ strategy:config（禁奖） | E1001 缺理由 | 内定理由必填（红线 F3） |
| prize_rule_remove / list | — | — | 同上 | — | — |

**D. 活动管理（activity）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| activity_page | status, keyword | 分页 | lottery:control | — | — |
| activity_get | id | 详情+各奖项进度（视图派生） | lottery:control | E1004 | — |
| activity_upsert | 活动字段 | id | activity:create / :edit | E1001 | — |
| activity_delete | id, confirm_text(活动名) | void | activity:delete | E1005 | 仅 draft 可删 |
| activity_set_status | id, action(activate/pause/complete/archive) | void | activity:draw；archive 需 activity:export | E4005/4006 | 状态机 §9.1 |
| activity_pool_copy | from_activity_id, to_activity_id | count | activity:edit | E1005 | 从上一场复制名单池（R9） |
| activity_style_get / set | id, style_config(JSON) | — | activity:edit | E1001 Schema 校验失败 | 三层优先级见 §17.2.3 |
| activity_export_results | id, mask_phone | xlsx bytes | activity:export | — | 中奖名单导出 |

**E. 轮次与抽奖（round / draw，本系统核心域）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 幂等/说明 |
|------|----------|------|------|--------|-----------|
| round_list | activity_id | 轮次+进度 | lottery:control | — | — |
| round_upsert | activity_id, ap_id, name, repeat_policy, batch_size, kind, parent_round_id | id | lottery:control | E1005/E4005 | 仅 draft 可改 |
| round_delete | id | void | lottery:control | E4004 | 仅 draft |
| round_freeze | id | {pool_total, member_hash, seed_hash} | lottery:draw | E4001/4002/4006 | 生成池快照+种子，**公示 seed_hash**（红线 F1） |
| round_unfreeze | id | void | lottery:draw | E4004 | 未开奖才可；审计 |
| round_start | id | void | lottery:draw | E4004 | 大屏开始滚动 |
| round_draw | id | winners[]（seq, 姓名, 部门, claim_code…） | lottery:draw | E4003/4004/4005/4008 | **核心事务**：BEGIN IMMEDIATE → 校验→ChaCha20(seed) 洗牌→写 win_record+draw_event→COMMIT（红线 F2/F4） |
| round_finish | id | void | lottery:draw | E4004 | 提前收束进入待确认 |
| round_confirm | id | void | lottery:draw | E4004 | "有效"：占名额+轮后自动备份 |
| round_void | id, reason | void | lottery:draw | E1001/E4004 | "作废"：不占名额，中奖逐条置作废 |
| round_redraw | base_round_id, reason | 新轮 id | lottery:draw | E4004/E1001 | 补抽轮：继承配置，kind=1（R1） |

**F. 大屏与预览（display）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| display_state_get | window(display/preview) | 渲染数据包（活动/样式解析结果/当前轮/池摘要/主题/音乐配置） | lottery:control | — | **预览与正式同管道**（红线 U3） |
| window_open | kind(display/preview), payload | void | lottery:control | E6003 | 打开/聚焦大屏窗口 |
| display_config_update | 事件推送（非命令） | draw://state, display://cfg | display:control | — | 后端广播给两窗口 |

**G. 中奖核验（win，领奖闭环 R1/R7）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| win_search | query(确认码/工号/姓名), exact | 记录列表 | record:view | — | 扫码枪模式=确认码精确查询 |
| win_claim | ids, operator | {ok:[], failed:[{id, code}]} | record:claim | E4009 已核销 | 防重复领取 |
| win_forfeit | id, reason | void | record:claim + record:void | E1001 | 弃奖：释名额、台账留痕 |
| win_void | id, reason | void | record:void | E1001/E4004 | 作废：释名额 |
| win_export_ledger | activity_id, kind(all/unclaimed) | xlsx bytes | record:export | — | 台账：状态/时间/核验人；未领取单独清单（R7） |

**H. 记录、回看与公平性（record / draw_event / fairness）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| record_page | activity_id, prize_id, claim_status, keyword, page | 分页 | record:view | — | — |
| record_stats | activity_id | {total, claimed, pending, forfeited, voided, claim_rate} | record:view | — | 仪表盘复用 |
| draw_event_list | round_id | 事件流 | record:view | — | 回看驱动数据（FR-17） |
| fairness_report | activity_id | html bytes | record:view | — | 算法说明+seed_hash+seed(开奖后)+池哈希+内定披露+验证指南（红线 F1/F3） |
| fairness_verify | round_id | {match: bool, expected: [], actual: []} | 登录态 | E4004 | **验证页**：用 seed+池快照+algo_ver 重算并比对落库结果（R4） |

**I. 审计（audit）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| audit_page | action, user, time_range, page | 分页 | log:view | — | 时间轴视图复用 |
| audit_export | 同上 | xlsx/pdf bytes | log:view | — | — |
| audit_verify_chain | from_seq, to_seq | {checked, broken_at?, ok} | audit:verify | — | 哈希链完整性校验（NFR-09） |

**J. 备份与重置（backup / reset）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| backup_create | kind, encrypt, passphrase | backup_record | backup:export | E1007/E1008 | 在线备份 + sha256 + 可选 AES-GCM |
| backup_list | — | 列表 | backup:manage | — | 含状态与 sha256 |
| backup_verify | id 或 file_path | {sha_ok, integrity_ok, schema_version} | backup:manage | E5001 | 校验：哈希+试开库 integrity_check |
| backup_restore | file_path, passphrase, confirm_text("RESTORE") | 报告 | backup:restore | E5001/5002/5007 | **先自动做恢复前备份**（红线 A3），迁移导入同走此链 |
| backup_prune | — | count | backup:manage | — | 按保留策略清理 |
| data_reset | scope(business/logs/all), confirm_text("RESET"), reason | void | system:reset | E1006 | 重置前自动备份（红线 A3） |

**K. 配置与支撑（setting / dict / sensitive / help）**

| 命令 | 关键入参 | 出参 | 权限 | 说明 |
|------|----------|------|------|------|
| setting_get | scope | 配置集合 | 登录态 | 外观/大屏/样式预设/安全/数据策略 |
| setting_set | key, value | void | setting:edit | Schema 校验；审计 SETTING_UPDATE；广播 display://cfg |
| dict_list/upsert/delete | dtype… | — | dict:manage / dict:edit | — |
| sw_page/upsert/delete/import | … | — | sensitive:manage / sensitive:edit | 导入去重 |
| help_page/upsert/delete | … | — | help:edit | 富文本入库前 sanitize（XSS） |

**L. 系统与运维（sys / ops）**

| 命令 | 关键入参 | 出参 | 权限 | 错误码 | 说明 |
|------|----------|------|------|--------|------|
| sys_info | — | 版本/构建号/DB 大小/磁盘/keyring 状态/降级清单 | 登录态 | — | 健康检查聚合 |
| sys_health | — | 检查单（DB integrity/审计链/备份新鲜度/磁盘 ≥500MB） | ops:view | — | 仪表盘红绿灯 |
| ops_db_stats / ops_data_browse | table… | 表结构/行数/分页数据 | ops:view | — | 数据浏览（掩码） |
| ui_bootstrap | — | 菜单+权限+主题+字典一次性包 | 登录态 | — | 减少启动往返 |
| migrate_from_v1 | zip/json 路径, passphrase?, confirm | 迁移报告（§21） | migrate:run | E5001/5002 | 内置迁移工具（FR-26） |

### 10.3 事件频道（后端 → 前端单向广播）

| 频道 | 载荷 | 触发 | 消费窗口 |
|------|------|------|----------|
| draw://state | {round_id, status, pool_total, seed_hash, drawn_count…} | 轮次状态任何变化 | 大屏/管理端/预览 |
| draw://winners | {round_id, winners[], final: bool} | round_draw 事务提交后 | 大屏（动画表演）、预览 |
| display://cfg | {theme, style, elements_visible…} | setting_set / activity_style_set | 大屏/预览（跨窗口实时换肤） |
| audit://appended | {seq, action} | 审计写入 | 管理端日志页（实时滚动） |
| system://degraded | {level, kind, msg} | 任一降级触发（§14） | 全部窗口常驻警示 |

## 11. 异常处理设计

### 11.1 错误分层（thiserror）

```
core::Error        —— 领域错误（含错误码枚举 + 上下文）
  ↑ repo::Error    —— rusqlite/IO 错误转译（去 SQL 细节，防泄露内部结构）
    ↑ ipc::ApiError —— 序列化为统一失败包络 {ok, code, msg, detail}
```

- 每层用 `#[from]` 收敛下层错误，**禁止跨层透传底层错误字符串**（防 SQL/路径信息泄露给前端）；
- `context()` 方法附加业务上下文（如 `round_id`）；
- 每个错误码在 `core::ErrorCode` 枚举中**单点定义**，msg 模板与前端映射（§12.1）同源生成。

### 11.2 错误码总表（唯一权威表，前端文案由该表生成）

**E1xxx 通用**

| 码 | 含义 | 典型场景 | msg 模板要点 | 处置 |
|----|------|----------|--------------|------|
| E1001 | 参数校验失败 | 缺理由/超长/格式非法 | 指明字段与期望值 | 不重试 |
| E1002 | 会话失效/过期 | token 过期、窗口校验失败 | 请重新登录 | 引导登录 |
| E1003 | 权限不足 | 权限守卫拦截 | 联系管理员开通 {permission_label} | 不重试 |
| E1004 | 资源不存在 | id 查无、已软删 | 该记录可能已被删除 | 刷新列表 |
| E1005 | 状态冲突 | 非状态机合法迁移 | 当前状态 {s}，不能执行 {op} | 刷新状态 |
| E1006 | 确认文本不匹配 | 危险操作二次确认 | 重新输入确认文本 | 不重试 |
| E1007 | 磁盘空间不足 | <500MB | 清理磁盘后重试 | 阻断写操作 |
| E1008 | 文件读写失败 | U 盘拔出/权限 | 检查存储设备 | 可重试 |

**E2xxx 认证**

| 码 | 含义 | 处置 |
|----|------|------|
| E2001 | 用户名或密码错误（不区分哪个错） | 计数，5 次锁 10 分钟 |
| E2002 | 账号已锁定 | 显示解锁剩余时间 |
| E2003 | 密码已过期 | 强制改密流程 |
| E2004 | 账号已停用 | 联系管理员 |
| E2005 | 首次登录须改密 | 改密后重建会话 |

**E3xxx 名单导入**

| 码 | 含义 | 处置 |
|----|------|------|
| E3001 | 模板列缺失 | 返回缺失列名，引导下载模板 |
| E3002 | 行数据非法 | 附行号明细 + 错误行 xlsx 回传 |
| E3003 | 工号重复 | 附重复工号清单（可选"覆盖更新"模式重试） |
| E3004 | 超出导入上限 | 拆分文件 |
| E3005 | 文件格式不支持 | 仅 .xlsx |
| E3006 | 图片超限/损坏 | 压缩重传 |

**E4xxx 抽奖域**

| 码 | 含义 | 处置 |
|----|------|------|
| E4001 | 轮次未冻结 | 先执行"准备" |
| E4002 | 名单池人数不足 | 显示池数/需求数；提示减名额或导名单 |
| E4003 | 重复中奖策略冲突 | 建议改策略或放行部分 |
| E4004 | 状态机非法迁移 | 刷新轮次状态 |
| E4005 | 名额已满 | 结束本轮 |
| E4006 | 活动未激活/已结束 | 先激活活动 |
| E4007 | 抽取遇到禁抽/禁奖人员 | 引擎自动跳过并记录，仅全员不可抽时报此码 |
| E4008 | 名单池与冻结快照不一致（防篡改哨兵） | 立即暂停并提示审计介入 |
| E4009 | 重复核销 | 显示已核销时间/核验人 |
| E4010 | 补抽轮溯源断裂 | 不可建补抽轮 |

**E5xxx 数据资产**

| 码 | 含义 | 处置 |
|----|------|------|
| E5001 | 备份文件校验失败 | sha256 不符提示换文件 |
| E5002 | 备份/迁移版本不兼容 | 显示两侧 schema_version |
| E5003 | 主密钥不可用 | 进入恢复码流程（§15.2） |
| E5004 | 字段解密失败 | 显示掩码并标记 key_mismatch，不阻断 |
| E5005 | 数据库文件损坏 | 自动走损坏自愈（§14 D1） |
| E5006 | 审计链只增保护触发（DB 触发器） | 属于程序缺陷，立即上报 |
| E5007 | 恢复码校验失败 | 重试计数后冷却 |
| E5008 | 审计哈希链校验断裂 | 展示断点 seq，引导冻结现场+人工介入 |
| E5009 | 备份恢复失败（中途异常） | 自动回滚到恢复前状态 |

**E6xxx 系统**

| 码 | 含义 | 处置 |
|----|------|------|
| E6001 | 数据库打开失败 | 检查文件占用/权限，进安全模式 |
| E6002 | 数据库迁移失败 | 阻断启动，提示最近备份路径 |
| E6003 | WebView/窗口通信失败 | 提示重启应用 |
| E6004 | 已启用渲染降级（信息级） | 大屏提示简易动画模式 |

### 11.3 panic 策略

- core/repo 层**禁止 panic**（clippy lint 约束 unwrap/expect，仅测试与启动期例外）；
- IPC 边界 `catch_unwind`：单条命令 panic 捕获后转 E6003 并 `error!` 日志，**进程不崩**（现场第一优先）；
- 启动期（迁移/密钥初始化）panic 允许直接退出并弹出原生错误框（宁可不开业，不可带病营业）。

### 11.4 前端错误处理规则

- 全局 `ApiClient` 统一捕获包络：E1002 → 登录页；E4005/E1005 → 自动刷新对应列表；其余 → antd `message.error(msg)`（msg 含下一步）；
- 渲染异常用 React ErrorBoundary 按页面粒度兜底（"该页面发生错误，可刷新或返回"）；
- 一次操作只出现一条全局错误提示（红线 U2）。

### 11.5 抽奖事务原子性与崩溃恢复（NFR-05）

**事务边界**（单条 `round_draw` 命令）：

```
BEGIN IMMEDIATE;
  1. SELECT 轮次 (status 校验，行锁由写锁保证)
  2. 读池快照成员 + 过滤(禁抽/禁奖/重复策略/已在领奖态名单)
  3. ChaCha20Rng::from_seed(seed) → 按 weight 展开洗牌 → 取前 batch 名额
  4. INSERT win_record × N + INSERT draw_event × 2
  5. UPDATE draw_round.drawn_count/status
COMMIT;  → 广播 draw://winners → 轮后自动备份（事务外，失败仅告警）
```

**崩溃恢复矩阵**

| 崩溃时点 | 现象 | 重启后行为 |
|----------|------|-----------|
| COMMIT 前 | WAL 回滚，无落库 | 轮次停在 drawing，提示"有未完成轮次"人工重抽 |
| COMMIT 后、广播前 | 已落库未展示 | 启动扫描：轮次存在 winners 但状态 drawing → 提示操作员核验后 confirm |
| confirm 前 | pending_confirm | 正常，等待确认 |
| 已 confirm | finished | 无损 |

## 12. 常量与枚举

### 12.1 单源机制（双端一致）

- 权威源：`crates/core/src/constants.rs`（Rust `const` + `enum` + `strum`）；
- `build.rs` 生成 `ui/src/gen/constants.json`（含权限码、错误码 msg 模板、枚举中文标签），前端由 JSON 生成 TS 类型（`as const`），**禁止前端手写重复常量**；
- CI 校验：JSON 与 Rust 源 diff = 0。

### 12.2 权限码（53 个，§FR-02/§10 全表引用）

延续 v1.4.1 的 47 码命名（零迁移学习成本）+ 新增 6 码：

| 分组 | 权限码 |
|------|--------|
| 抽奖 | lottery:draw、lottery:control、display:control |
| 奖项 | prize:manage、prize:create、prize:edit、prize:delete |
| 名单 | participant:manage、:create、:edit、:delete、:import、:export |
| 记录与核验 | record:view、record:export、record:claim、record:void、**record:forfeit(新)** |
| 活动增补 | activity:create、:edit、:delete、:draw、:export、**activity:archive(新)** |
| 策略 | strategy:config、strategy:edit、strategy:fixed |
| 用户角色 | user:manage、user:create、:edit、:delete、:reset、role:manage、role:view |
| 备份重置 | backup:manage、backup:export、backup:restore、backup:clear、system:reset |
| 设置配置 | system:setting、setting:edit、dict:manage、dict:edit、sensitive:manage、sensitive:edit、help:edit、menu:manage |
| 审计运维 | log:view、**audit:verify(新)**、ops:view、ops:operate |
| 资产与迁移 | **export:plain_phone(新，明文手机号导出独立授权)**、**migrate:run(新)** |

**继承规则（沿用 v1.3.0 已验证语义）**：页面级权限自动涵盖其全部按钮权限；`record:claim`、`record:void`、`record:forfeit`、`export:plain_phone`、`strategy:fixed`、`system:reset`、`backup:clear` **不参与继承**，必须显式授予。内置角色：admin（全量）、operator（缺省无内定/无审计链校验）、auditor（只读 + audit:verify）。

### 12.3 审计动作枚举（audit action）

| 分组 | 动作 |
|------|------|
| 会话 | LOGIN、LOGOUT、PASSWORD_CHANGE、LOGIN_FAILED、ACCOUNT_LOCKED |
| 名单 | PARTICIPANT_CREATE/UPDATE/DELETE/RESTORE/PURGE/IMPORT/EXPORT/EXPORT_PLAIN(新) |
| 奖项 | PRIZE_CREATE/UPDATE/DELETE、ACTIVITY_PRIZE_BIND/UNBIND |
| 活动 | ACTIVITY_CREATE/UPDATE/DELETE/STATUS_CHANGE/ARCHIVE(新)/POOL_COPY(新)/EXPORT |
| 策略 | STRATEGY_UPDATE、STRATEGY_FIXED_SET |
| 轮次 | ROUND_CREATE/UPDATE/DELETE/**FREEZE(新)**/UNFREEZE(新)/START(新)/CONFIRM(新)/VOID(新)/REDRAW(新) |
| 抽奖 | LOTTERY_DRAW、WIN_REVEALED(新) |
| 核验 | RECORD_CLAIM、RECORD_BATCH_CLAIM、RECORD_BATCH_UNCLAIM、WIN_FORFEIT(新)、RECORD_VOID |
| 资产 | BACKUP_EXPORT/IMPORT/AUTO(新)/PRUNE(新)/RESTORE、SYSTEM_RESET、KEY_RECOVERY_USED(新)、MIGRATION_RUN(新) |
| 审计自证 | AUDIT_VERIFY(新)、FAIRNESS_VERIFY(新) |
| 系统 | SETTING_UPDATE、MENU_CONFIG_UPDATE/RESET、USER_CREATE/UPDATE/DELETE、ROLE_UPDATE、OPS_MAINTAIN、HELP_UPDATE、DICT_UPDATE、SENSITIVE_UPDATE |

### 12.4 业务枚举

| 枚举 | 取值 |
|------|------|
| DrawMode | 0 姓名滚动 rolling / 1 大转盘 wheel / 2 九宫格 grid / 3 老虎机 slot |
| ActivityStatus | 0 draft 草稿 / 1 active 进行中 / 2 paused 暂停 / 3 completed 已结束 / 4 archived 已归档 |
| RoundStatus | 0 draft / 1 frozen / 2 drawing / 3 pending_confirm / 4 finished / 5 voided |
| ClaimStatus | 0 待领取 / 1 已领取 / 2 弃奖 / 3 作废 |
| RepeatPolicy | 0 轮内唯一 / 1 活动内唯一（默认）/ 2 允许重复中奖 |
| ParticipantStatus | 0 正常 / 1 禁抽 / 2 已删除（回收站） |
| RuleType | 1 内定 / 2 禁止中此奖 |
| BackupKind | 0 手动 / 1 启动自动 / 2 轮前自动 / 3 每日自动 |
| Theme | festive 喜庆红金 / business 商务蓝 / dark 暗金奢华（+ custom 自定义主色） |
| SensitiveCategory | 0 政治敏感 / 1 色情低俗 / 2 侮辱谩骂 / 3 自定义 |

### 12.5 数值常量（限额与默认值）

| 常量 | 值 | 说明 |
|------|----|------|
| MAX_IMPORT_ROWS | 20000 | 单次 Excel 导入上限 |
| MAX_PHOTO_KB | 64 | 头像压缩上限 |
| MAX_BATCH | 100 | 单轮单批抽取上限 |
| WEIGHT_RANGE | 1–10 | 中奖权重 |
| PWD_MIN_LENGTH | 8 | 默认密码策略（可配置：大写/数字/符号要求、90 天有效期） |
| LOGIN_FAIL_LOCK | 5 次 / 600 秒 | 锁定策略 |
| SESSION_TTL_MS | 12 小时 | 全天活动会话；管理端空闲 30 分钟锁屏（本地口令解锁），大屏不锁 |
| BACKUP_KEEP_MANUAL | 30 份 | 手动备份保留 |
| BACKUP_KEEP_AUTO | 10 份 | 自动备份滚动保留 |
| CLAIM_CODE_LEN | 8 | 字母表 30 字符（去除 I O 0 1 Z 易混淆字符：ABCDEFHJKLMNPQRSTUVWXY23456789；2026-12-20 勘误，原写“23 字符”与字符串不符） |
| POOL_FREEZE_TIMEOUT | 10 分钟 | 冻结超时未开奖提醒（可关闭） |
| LOG_FILE_MAX_MB / KEEP_DAYS | 20 / 14 | 日志滚动（§13.4） |
| PHONE_MASK_RULE | 138****5678 | 掩码预生成 |
| WHEEL_SPIN_RANGE | 4–6 秒，4–8 圈 | 动画预算（可配） |
| ALGO_VER | v1-fisher-yates-chacha20 | 抽奖算法版本（写进公平性报告） |

## 13. 日志与审计

### 13.1 运行日志格式（tracing → JSON lines 文件）

**单行样例**

```json
{"ts":"2026-12-19T19:04:05.123+08:00","lvl":"INFO","tgt":"lottery_rs::draw","evt":"round_draw_ok","tid":"0f1c2a","uid":2,"user":"op01","round_id":3,"detail":{"batch":5,"elapsed_ms":58,"pool_total":812,"winners_seq":[1,2,3,4,5],"seed_hash":"9b74a9…"}}
```

**字段规范**

| 字段 | 类型 | 说明 |
|------|------|------|
| ts | ISO8601 含东八区偏移 | 统一 Asia/Shanghai |
| lvl | ERROR/WARN/INFO/DEBUG | 级别矩阵见 13.3 |
| tgt | 目标模块 | `lottery_rs::{module}` |
| evt | snake_case 事件名 | 与 audit action 同词根 |
| tid | 6 hex | 每条 IPC 命令一个 trace id，串联该命令全部日志 |
| uid / user | 数字/文本 | 操作者 |
| 资源键 | round_id / ap_id / win_id… | 业务定位 |
| detail | 对象 | 扩展字段；**禁止出现明文手机号**（序列化前统一 mask，测试锁定） |

### 13.2 级别矩阵

| 级别 | 用途 | 示例 |
|------|------|------|
| ERROR | 数据损坏、密钥服务失败、事务回滚、迁移失败 | E5005、E6002、round_draw rollback |
| WARN | 降级触发、备份失败、审计链断裂、重试、锁竞争超时 | E1007、E5008 |
| INFO | 状态迁移、业务事件、审计写入流 | round_frozen、win_claim_ok |
| DEBUG | 渲染帧率、IPC 耗时、SQL 计数（默认关闭，诊断开关打开） | draw_fps |

### 13.3 文件滚动

- 路径：`{数据目录}/logs/app-YYYYMMDD.log`；单日超 20MB 切 `.1`；保留 14 天自动清理；
- 运行日志与审计表**双轨**：审计事件在 INFO 流同步镜像一份（evt=audit，便于全文检索），权威源仍是 DB 哈希链。

### 13.4 审计哈希链（防篡改，A1/F 系红线）

- `seq` 全局连续（独立自增，与 id 解耦）；
- `hash = SHA256(prev_hash || '\n' || ts || '|' || username || '|' || action || '|' || target_kind || '|' || target_id || '|' || canonical(detail))`，canonical = JSON 键排序压缩串；
- 创世：首条 `prev_hash = app_meta.audit_genesis_hash`（安装时随机生成并同样入链）；
- 写入在**同一事务**内完成（业务操作与审计同生共死：业务回滚则审计不入链，业务提交则审计必然在链上）；
- 校验：`audit_verify_chain` 全量重算比对；前端审计页每 50 条插一次链校验探针。

### 13.5 隐私与脱敏规则（日志视角）

| 数据 | 规则 |
|------|------|
| 手机号 | 日志/审计 detail 一律掩码（138****5678），全链路测试锁定 |
| 密码/口令/恢复码 | 任何级别日志禁止出现（含长度提示都不允许） |
| 备份口令 | 不落日志 |
| 头像 | 不入日志 |

## 14. 降级处理策略

**设计原则**：现场优先级 = 大屏能继续 > 数据不丢 > 体验完整。凡降级必须：自动触发、用户可见（`system://degraded` 事件 + 常驻横幅）、审计留痕、可恢复路径明确。

| # | 故障场景 | 检测点 | 降级动作 | 用户提示 | 恢复路径 |
|---|----------|--------|----------|----------|----------|
| D1 | SQLite 主库损坏 | 启动 `PRAGMA integrity_check` + 每日体检 | 隔离损坏文件（改名 `.corrupt-时间戳`）→ 自动恢复最近一份校验通过（E5001 拦截无效备份）的备份 → 恢复失败则进只读安全模式 | "数据库已从 X 月 X 日备份恢复，缺失区间请核对" | 人工核对缺失区间；修复后导出重建 |
| D2 | 磁盘剩余 < 500MB | 每次写事务前 | 阻断抽奖/导入/备份写操作，界面转只读横幅 | "磁盘空间不足，请清理后继续" | 清理磁盘；运维页一键清理过期备份与日志 |
| D3 | OS keyring 不可用（权限/损坏） | 启动检查 | 主密钥改由"恢复码 + 口令"派生（§15.2），功能不缺，仅提示 | 顶部黄条"密钥保护已降级，请尽快修复系统凭据库" | 修复后执行 key_migrate 重新包裹主密钥 |
| D4 | 单条手机号解密失败（密钥迁移残留） | 行级 try | 显示掩码 + `key_mismatch` 标记，不阻断业务 | 该行提示"解密失败" | 重导入该行手机号 |
| D5 | 大屏帧率 < 30fps 持续 3s | rAF 帧率探针 | 逐级关粒子 → 降 DPR → 换低动效；仍差则建议切"姓名滚动" | "已自动开启省电动画" | 设置中调整或关闭降级 |
| D6 | lucky-canvas 加载/初始化异常 | 模块加载 catch | 兜底 CSS transform 转盘（同款视觉、纯 CSS 实现） | 大屏角标"简化动画模式" | 重启应用 |
| D7 | Fullscreen API 失败 | catch | 记住偏好 + 常驻 F11 引导按钮 | "按 F11 进入全屏" | 用户手动全屏 |
| D8 | 大屏窗口创建失败（显卡/驱动） | window_open 错误 | 自动切"单窗口模式"：管理端内嵌大屏路由（保留 hash 路由行为），主屏/副屏由用户拖拽分屏 | "已切换单窗口模式" | 换机器或重启 |
| D9 | 背景音乐解码失败 | catch | 静默跳过，快捷键 M 提示不可用 | 播放器显示"音频不可用" | 更换 MP3 |
| D10 | 自动备份写入失败（U 盘被拔/权限） | backup 错误 | 内存快照暂存 + 3 次重试 + 强提示 | "自动备份失败，请立即手动导出" | 手动备份到本机 |
| D11 | 抽奖中途进程被杀（断电/误杀） | 启动扫描 drawing/pending_confirm 轮次 | 弹"现场恢复向导"：展示未完成轮次详情 → 人工选择"核验后确认"或"整轮作废"，**绝不静默自动处理**（公平性优先） | 恢复向导弹窗 | 裁决后正常续场 |
| D12 | 时钟回拨/时区变化 | monotonic 计数器比对 | 落库时间以逻辑计数器为准 + 标记 clock_anomaly | 后台警告 | 运维校正时钟 |

## 15. 数字资产保护设计

### 15.1 资产清单与威胁模型

| 资产 | 内容 | 威胁 |
|------|------|------|
| 名单 PII | 姓名/部门/工号/手机号（密文）/头像 | 泄露、误删、清库 |
| 业务数据 | 奖项/活动/轮次/中奖记录/核销台账 | 篡改、丢失 |
| 凭证与公平性 | 账号口令、种子、哈希链、公平性报告 | 篡改、抵赖 |
| 备份集 | 本地滚动备份 + 外置副本 | 损坏、丢失、被替换 |
| 密钥材料 | 主密钥、恢复码 | 泄露、不可用 |

### 15.2 密钥管理（根除 P3）

```
首次启动：
getrandom(32B) → master_key
master_key → keyring 写入（服务名 lottery-rs，账号 = 机器标识）
key_check = SHA256(master_key || "check") → app_meta（启动快速校验 keyring 可用性）

恢复码（首次启动强制展示一次，可另存）：
recovery_code = base32(getrandom(20B))
KEK = argon2id(recovery_code)
wrapped_master = AES-256-GCM(KEK, master_key) → app_meta（仅此密文形态存储）

keyring 不可用时（D3）：用户输入恢复码 → argon2id 派生 KEK → 解出 master_key → 驻留内存运行
设备迁移：新机器首次运行选"从恢复码导入"→ 重新生成 keyring 条目
```

- 密码口令不参与主密钥派生（改密码不需要重加密业务数据）；argon2id 参数 RFC 9106 推荐（m=19MiB,t=2,p=1）；
- 旧版硬编码盐方案**明令废止**，迁移时用旧盐派生密钥解密手机号后立即以新主密钥重加密（§21）。

### 15.3 四防体系

**防丢**

| 层 | 措施 |
|----|------|
| 存储 | WAL + synchronous=FULL；断电靠 WAL 回放 |
| 备份节奏 | 启动自动 / 每轮 confirm 后自动 / 每日首次运行自动 / 手动（含 U 盘路径） |
| 保留策略 | 手动 30 份 + 自动 10 份滚动；`backup_prune` 只清 status=2 记录与对应文件 |
| 完整性 | 每份备份记录 sha256；恢复前先校验+试开库 integrity_check（E5001 拦截） |
| 恢复安全 | 恢复前自动做"恢复前备份"；恢复事务失败自动回滚（E5009） |

**防篡改**

| 层 | 措施 |
|----|------|
| 审计 | 只增触发器 + 哈希链 + 与业务同事务 |
| 公平性 | commit-reveal（seed_hash 先公示）+ 池快照 member_hash + `fairness_verify` 复算 + E4008 哨兵（池与快照不一致即暂停） |
| 口令 | argon2id + 登录锁定；敏感操作二次确认 |
| 文件 | 数据目录建议 NTFS 加密（运维手册提示，不代管） |

**防泄密**

| 层 | 措施 |
|----|------|
| 字段 | 手机号 AES-256-GCM 落库；`phone_mask` 预生成供列表直读 |
| 界面 | 默认掩码；明文仅在双权限（participant 权限 + export:plain_phone）导出时出现且强制审计 |
| 日志 | 全链路掩码（§13.5） |
| 会话 | 30 分钟锁屏（管理端）、会话 12 小时过期、令牌只存哈希 |
| 富文本 | 帮助文章入库前 sanitize（沿用旧实践） |

**防误删**

| 层 | 措施 |
|----|------|
| 名单 | 软删除回收站（30 天），`participant_purge` 需输入 DELETE + 理由 |
| 活动 | 仅 draft 可删，需输入活动名 |
| 重置 | system:reset + 输入 RESET + 理由 + 自动备份 |
| 台账 | 已核销作废需 record:void 权限 + 理由，不物理删除任何记录 |

### 15.4 PIPL（个人信息保护法）合规映射

| 义务 | 本系统落实 |
|------|-----------|
| 最小必要 | 仅收集抽奖必需字段（姓名/部门/工号/手机号/头像）；手机号可空 |
| 告知同意义务 | 首次启动隐私声明页（本地存储、不上传、删除途径） |
| 安全义务 | 加密存储、访问控制、审计 |
| 保存期限 | 活动归档时可配置"保留 N 天后一键清除 PII"（保留统计、清除姓名/手机号/头像，记录清除审计） |
| 删除权 | 管理端提供单人/批量 PII 清除与匿名化 |
| 自动化决策说明 | 公平性报告即"中奖规则说明 + 可验证"的对外文本 |

### 15.5 安装包完整性

- 发版产物：`LotteryRS-Setup-{ver}-x64.exe` + `LotteryRS-Portable-{ver}-x64.zip` + `SHA256SUMS.txt`；
- Windows 可选 Authenticode 签名（有企业证书时）；
- 应用"关于"页展示自身构建号与主程序 sha256（自校验入口），升级校验清单见运维手册。

## 16. 页面与交互设计

### 16.1 页面清单（管理端 18 页 + 大屏 + 预览）

| 路由 | 页面 | 对应旧功能 | 变化点 |
|------|------|------------|--------|
| /login | 登录 | 登录页 | — |
| /admin | 仪表盘（16 入口功能导航 + 统计 + 健康红绿灯 + 首次运行向导） | 仪表盘 | 新增健康红绿灯、首次四步向导 |
| /admin/prize | 奖项库 | 奖品管理 | 库+绑定双层 |
| /admin/participant | 名单管理（含回收站） | 名单管理 | 软删除回收站 |
| /admin/quick-register | 现场登记 | 现场登记 | 扫码枪自动提交 |
| /admin/strategy | 抽奖策略 + 内定申报 | 抽奖策略 | 内定理由必填、显性申报 |
| /admin/activity | 活动管理（含轮次四步面板） | 活动管理 | +轮次/冻结/确认 |
| /admin/record | 中奖记录 | 中奖记录 | +弃奖/补抽入口 |
| /admin/winner-verify | 中奖核验 | 中奖核验 | +扫码枪模式 |
| /admin/draw-history | 抽奖回看 | 抽奖回看 | draw_event 驱动 |
| /admin/fairness | 公平性中心（报告/验证页） | 公平性报告 | 独立页面（R4） |
| /admin/user | 用户与角色 | 用户管理 | 53 权限码 |
| /admin/dict · /admin/sensitive · /admin/help | 字典/敏感词/帮助 | 同旧 | — |
| /admin/log | 操作日志（表格+时间轴+链校验） | 操作日志 | 链校验按钮 |
| /admin/backup | 数据备份 | 数据备份 | 多副本/自愈 |
| /admin/setting | 系统设置（外观/大屏/样式预设/安全/数据） | 系统设置 | 主题单写者（U3） |
| /admin/menu · /admin/ops | 菜单/运维管理 | 同旧 | — |
| /display | 大屏（独立窗口） | 大屏 | 独立原生窗口 |
| /display?mock=1 | 预览（独立窗口） | 各处预览 | **与 /display 同组件**（U3） |

### 16.2 视觉与主题（antd 5 token 定制）

| 主题 | colorPrimary | 辅色 | 大屏底色/点缀 | 场景 |
|------|--------------|------|----------------|------|
| festive 喜庆红金（默认） | #C41E1A | 金 #D4A017 / 亮金 #FFD700 | 深红 #8B0000 渐变 + 金描边 | 年会 |
| business 商务蓝 | #1890FF | 白灰 | 蓝白浅底 | 客户答谢 |
| dark 暗金奢华 | #1F1F1F 底 | 金 #D4A017 | 黑金 | 晚宴 |

- ConfigProvider `theme.token`：borderRadius=6、fontFamily 见 16.3-12、controlHeight=32（大屏独立 token 放大）；
- **主题机制铁律（红线 U3 的实现）**：主题 token 只有一个写者（SettingStore → ConfigProvider），CSS 变量只写 `<html>` 一层且同键只声明一处；自定义主色必须派生 antd 全色阶（light-3/5/7/8/9、dark-2）——旧版 v1.4.1 事故的根因即"局部变量遮蔽 + 派生缺失 + 启动不应用"，重写以单写者架构根除；
- 大屏视觉延续节庆元素：灯笼（福/喜）、中式分隔符、祥云、金色粒子（可被 D5 降级关闭）。

### 16.3 中国大陆用户使用习惯细则（14 条，全部实现）

1. 全站简体中文 + antd `zh_CN`；表单日期 `yyyy-MM-dd`，大屏抬头"2026年12月19日 · 星期六"；
2. 数字千分位；奖品数量"3 台/份"量词展示；空位"暂无数据"配行动按钮（"去导入名单"）；
3. 对话框"取消在左、确定在右"（antd 默认即大陆习惯）；危险按钮红色 + Popconfirm；高危操作输入指定文本确认（16.1 已列）；
4. 表格默认 20 条/页（10/20/50/100 可选）、斑马纹、粘性表头、列筛选、批量选择工具条、Ctrl+F 聚焦搜索框；
5. 导入必有"下载模板"，错误行可导出回传（别让用户对屏幕抄错误）；
6. 操作反馈 ≤200ms；>1s 出骨架屏；批量操作显示进度条与结果摘要；
7. 抽奖大按钮 800ms 防抖 + 空格键开始/停止 + 按钮防连点；中奖名单全屏弹层 6 秒自动关闭 + 手动上滑回看（沿用旧习惯）；
8. 同一时刻只弹一个全局提示（红线 U2）；消息条 3 秒自动消失，重要确认用 Modal；
9. Esc 关闭最上层弹窗（但不退出大屏全屏，需确认）；F11 与内置全屏按钮双保险；
10. 大屏默认进入全屏 + 非全屏时呼吸按钮提醒（沿用 v1.3.0 已验证交互）；投影可读性：正文对比度 ≥ 7:1，标题字号 1080p 下 ≥ 72px；
11. 支持扫码枪（USB HID 键盘模拟）：现场登记与核验输入框监听"回车即提交"；
12. 字体栈：`PingFang SC, Microsoft YaHei, HarmonyOS Sans SC, Noto Sans CJK SC, sans-serif`（随系统，不打包字体文件）；
13. 错误文案结构 = 出了什么事 + 下一步怎么做（E 码模板生成，不出现英文术语）；金额/数量变更类操作前后对比展示；
14. 时区固定 Asia/Shanghai（UTC 存储本地展示）；周概念按"周一为一周开始"。

### 16.4 兼容性矩阵（页面兼容承诺）

| 维度 | 基线 | 说明 |
|------|------|------|
| Windows（主） | Win10 1809+ / Win11，WebView2 Evergreen ≥ 109（Chromium 内核） | 首选部署平台，全部功能 |
| macOS | 12+（WKWebView） | 次级支持 |
| 国产系统 | 麒麟 V10 / 统信 UOS：WebKitGTK ≥ 2.40（webkit2gtk-4.1） | 视觉降级可接受，抽奖/核验全功能 |
| JS 语法基线 | ES2020 | 不用 `Array.at`、`Object.hasOwn` 等新 API（WebView2 109 下可控但保守起见以 Babel 目标 es2020） |
| CSS 基线 | Grid / Flexbox / `aspect-ratio` / CSS 变量 | **禁用 `:has()`、container queries**（WebKitGTK 滞后）；Web Animations API 使用前特征检测 |
| 分辨率 | 管理端 1280×720 ~ 3840×2160；大屏 1920×1080 设计基准，1366×768 最小可用；21:9 超宽保持内容居中 | 布局 max-width + rem 缩放 |
| DPI | 100%–200% 缩放无损（4K canvas 按 devicePixelRatio 渲染） | 验收项 |
| 输入 | 鼠标/键盘/触屏（Surface 类设备）/扫码枪 | — |

### 16.5 快捷键（沿用旧版肌肉记忆）

| 键 | 大屏 | 管理端 |
|----|------|--------|
| Space | 开始/停止 | — |
| ← / →（PageUp/Down） | 切换奖项 | — |
| F11 | 全屏 | 全屏 |
| Esc | 退出全屏（需确认） | 关最上层弹窗 |
| M / S / C / H | 音乐 / 统计 / 校准 / 快捷键帮助 | — |
| Ctrl+F / Ctrl+Enter | — | 聚焦搜索 / 提交表单 |

### 16.6 大屏性能实现要点

- 名单 > 500 行时虚拟滚动（只渲染可视区 ± 50）；
- canvas 统一按 DPR 缩放；粒子系统对象池，帧率探针接 D5；
- 转盘扇区 > 40 时自动合并渲染图层（防止重绘开销）。

## 17. 前端按需集成规范（Ant Design 与 lucky-canvas）

### 17.1 Ant Design 5 按需引入

**引入方式**

```ts
// 允许：具名导入（ESM tree-shaking）
import { Button, Table, Modal } from 'antd';
import zhCN from 'antd/locale/zh_CN';
import 'dayjs/locale/zh-cn';
// 禁止：import antd from 'antd'（UMD 全量）
// 禁止：import 'antd/dist/antd.css'（v5 无此产物，以 CSS-in-JS 按需生成）
```

**样式策略**

- antd 5 样式随组件 CSS-in-JS 生成，生产构建用 `@ant-design/cssinjs` 的静态提取（`extractStaticStyle`）只产出所用组件的 CSS；
- 每个里程碑出 `vite-bundle-visualizer` 报告，antd 预算 350KB gzip 超标即回查误引入（如误打包全部 icon：`@ant-design/icons` 必须从 `@ant-design/icons/es/icons/...` 点位导入）。

**组件白名单（首发集，新增须体积评审）**

Button、Form、Input、InputNumber、Select、DatePicker、Table、Modal、Drawer、Tabs、Steps、Tag、Popconfirm、message、notification、Result、Empty、Tooltip、Switch、Slider、ColorPicker、Upload、Progress、Pagination、Breadcrumb、Menu、Layout、Divider、Space、Typography、Dropdown、Segmented、Statistic、Timeline、Checkbox、Radio、Alert、Skeleton、Spin、Tour（首次运行向导）。

### 17.2 lucky-canvas 按需引入

**17.2.1 引入边界（用户明确要求：不全量、只取所需）**

- 官方包结构：`lucky-canvas`（JS 核心，含 LuckyWheel/LuckyGrid 渲染能力）/ `@lucky-canvas/vue` / `@lucky-canvas/react` 等框架壳；
- 本项目**只 vendor JS 核心**：源码固化到 `ui/src/vendor/lucky/`，只保留 `LuckyWheel`（大转盘）与 `LuckyGrid`（九宫格）所需模块与其依赖的工具函数，删除其余；
- `ui/src/vendor/lucky/VENDOR.md` 记录：上游仓库地址、commit、裁剪清单、复刻步骤（license 遵循仓库协议随包保留）；
- 老虎机与姓名滚动**不引第三方**：React 自研（旧版即自研，动画改 CSS/ Web Animations + rAF）。

**17.2.2 运行时接口（vendor 层封装成 React 组件）**

| 能力 | 用途 |
|------|------|
| `new LuckyWheel({...config})` → mount | 转盘初始化 |
| `instance.play()` | 长滚动（run 状态，纯表演） |
| `instance.stop(() => {...})` | 定格回调（此时中奖名单早已落库，动画只负责演出） |
| 事件 onStart / onEnd | 埋点与音效钩子 |

**17.2.3 配置 Schema（完整沿用 v1.4.0 已验证的 luckyStyle 体系）**

三层优先级：`activity.style_config` > 系统预设 `setting.stylePreset_*` > 内置默认 `PRESET_*`（深合并语义：数组整体替换、undefined 不覆盖）。

| 模式 | 主要可配字段（Schema 文件 `core::style` 权威定义） |
|------|------|
| wheel 大转盘 | width/height、blocks[]（圈层：radius、background 渐变、边框、装饰灯）、prizes[]（扇区 background/字体 fonts/图标 imgs）、buttons[]（中心按钮 radius/字体/背景）、defaultConfig（gutter/offsetRadius/radius/动画速度）、defaultStyle（兜底字体 fontSize/fontColor/wordWrap/lengthLimit） |
| grid 九宫格 | rows/cols、blocks[]（外框/内框/中心格）、prizes[]（格子）、buttons[]、activeStyle（高亮）、defaultConfig、defaultStyle |
| slot 老虎机（自研） | 机框样式、slots 转轴（数量/长度/滚动速度）、开奖高亮线、装饰灯、音效 |
| rolling 姓名滚动（自研） | 滚动方向/行数/字号/停留时长/进入动效/万人名单降级策略 |

- 样式编辑器页面结构平移旧版（四模式分组表单 + 渐变输入校验 + JSON 导入导出 + 恢复默认 + 只保存差异项）；
- Schema 校验在 Rust 侧（serde 反序列化 + 渐变格式校验），坏 JSON 返回 E1001 而不是渲染白屏。

**17.2.4 预览同链路（红线 U3 的落地）**

1. `/display?mock=1` 与 `/display` 渲染**同一 `<LuckyStage>` 组件**；
2. 样式解析 `resolveStyle(activity_config, preset, default)` 在 Rust 侧统一实现并经 `display_state_get` 下发（前端不再各自解析，从架构上杜绝"编辑器预览 ≠ 大屏"）；
3. mock 数据工厂产出与真实池快照同 Schema 的假名单（种子固定，演示可复现）；
4. E2E 用例锁定：改样式 → 预览窗口与（mock 关闭后的）大屏计算样式逐字段一致。

---

# 第四部分 · 编码与测试（S4–S5）

## 18. 工程结构与编码规范

### 18.1 目录结构

```
lottery-rs/
├── crates/
│   ├── core/            # 领域层：实体/错误码/状态机/抽奖引擎/审计链/策略（零 Tauri 依赖）
│   │   └── src/{entities,error,draw,audit,backup,style,strategy}.rs
│   ├── repo/            # 数据层：rusqlite 连接/迁移器/各仓储/备份读写/校验
│   │   └── migrations/V1__baseline.sql …
│   └── ipc/             # Tauri 命令层：DTO/权限守卫/事件广播（禁止业务逻辑）
├── src-tauri/           # Tauri 应用壳：窗口/生命周期/系统能力/托盘
│   └── tauri.conf.json  # capabilities 最小权限（只开文件对话框/窗口控制）
├── ui/                  # React + antd 按需
│   └── src/
│       ├── gen/         # build.rs 生成的常量/错误码 JSON（禁止手改）
│       ├── vendor/lucky/# lucky-canvas 核心裁剪（17.2.1）+ VENDOR.md
│       ├── api/         # invoke 封装：包络解包/错误映射/E1002 跳登录
│       ├── pages/       # 16.1 页面清单
│       └── components/
├── docs/                # 四册交付文档 + 本设计文档
├── worklog.md           # 工作日志（每阶段追加）
├── AGENTS.md            # 工程规范（根 + 每模块，延续旧项目惯例）
└── scripts/             # build.rs 辅助、发版脚本、红线 grep 清单
```

### 18.2 编码规范（CI 强制）

| 项 | 规则 |
|----|------|
| Rust 格式 | `cargo fmt`；CI 检查 diff 为零 |
| Rust lint | `clippy --workspace --all-targets -- -D warnings`（测试豁免 unwrap） |
| TS | strict 全开；`any` 禁用（lint error）；未使用导出 warning |
| 提交 | Conventional Commits（feat/fix/docs/test/chore/refactor） |
| 分支 | trunk-based：feature 短生命周期，PR 必须自测清单 |
| 注释 | 业务函数中文注释；公共 API rustdoc/TSDoc |
| 禁词 grep（CI） | `Math.random(`、`localStorage.setItem(`（白名单外）、`unwrap()`（src 内）、`expect(`（src 内）、`DEFAULT_SALT`、`password.*plaintext` —— 命中即失败 |
| AGENTS.md | 每模块一份"给 AI/新人的开发须知"，结构与旧项目一致 |

## 19. 测试策略

### 19.1 单元测试（crates/core、repo）

- 目标：core 行覆盖 ≥ 85%（NFR-08）；
- repo 测试用 `Connection::open_in_memory()`，迁移器先行；
- 重点：状态机迁移表全路径、重复中奖策略矩阵（3 策略 × 禁抽/禁奖/已中奖交叉）、权重展开、深合并样式解析、错误码→文案映射完整性（枚举与模板一一对应）。

### 19.2 公平性统计测试（红线 T1/F1 的数学证明）

- 用固定 seed 断言：同 seed + 同池 → 同结果（可复现性）；
- χ² 均匀性：10000 人池抽 100 万人次，每名中奖频次卡方检验 p > 0.01；
- 权重正确性：weight=5 与 weight=1 的期望频次比 5:1（±5%）；
- commit-reveal：freeze 后 seed_hash 与 reveal 后 seed 满足 SHA256 关系。

### 19.3 审计与资产测试

- 触发器测试：UPDATE/DELETE audit_log 必须 RAISE；
- 哈希链：插入 1000 条 → 抽查改一条 detail（测试直连库）→ `audit_verify_chain` 必须定位断点；
- 备份往返：create → 校验 → restore → 行数与抽样一致性；备份文件被篡改 1 字节 → E5001；
- 崩溃矩阵：§11.5 四个时点各注入 kill -9，重启断言恢复行为符合表。

### 19.4 集成测试（ipc 层）

- 每条 API 至少 1 正常 + 1 权限拒绝（E1003）+ 1 会话失效（E1002）用例；
- 轮次四步流程端到端：freeze→start→draw→confirm 与 freeze→start→draw→void 的名额差异断言；
- 弃奖→补抽轮→台账断言（R1 闭环验收）。

### 19.5 前端测试

- vitest：resolveStyle 纯函数、掩码、日期格式化、包络解包；
- Playwright 冒烟：登录 → 导入 20 人 → 建活动 → 冻结 → 开奖 → 确认 → 核销 → 导出台账 → 预览一致性断言（U3 锁定）。

### 19.6 性能测试

- 10000 人导入 ≤ 60s；万人大屏名单滚动 ≥ 30fps；
- 开奖命令 P95 ≤ 1s（含事务与 100 批量）。

### 19.7 混沌/降级演练

- 逐项触发 §14 D1–D12（拔 U 盘、填满磁盘、改坏 keyring、杀进程…），断言：降级可见、数据不丢、恢复路径可达。

### 19.8 UAT 现场演练清单（40 项，验收前人工执行）

覆盖：首次运行向导四步、导入含错误行名单、样式编辑→预览=大屏、主题三态切换、四步开奖节奏、Space 防抖、弃奖补抽、扫码枪核销、断电重启恢复向导、备份到 U 盘与恢复、审计链校验、多窗口关闭顺序、DPI 150%/200% 视觉、1366×768 大屏可用性、F11 全屏、中文报错文案检查……（发版时在 docs/快速入门指南.md 附完整清单，逐项打勾留档）。

---

# 第五部分 · 交付（S6）

## 20. 里程碑计划

| 里程碑 | 内容 | 交付物 | 门禁检查 |
|--------|------|--------|----------|
| M0 骨架 | workspace + Tauri 窗口 + IPC hello + CI | 可运行白窗口 | clippy 零告警；fmt 零 diff；红线 grep 生效 |
| M1 数据与账号 | 迁移器 + 全表 DDL + 登录/RBAC/审计链 + keyring | 可登录的壳 + 核心单测 | 触发器与链测试过；schema 冻结 |
| M2 筹备功能 | 名单（导入导出/回收站）、奖项库、活动、策略、设置、字典/敏感词/帮助 | 筹备闭环可用 | API 集成测试齐；导入 2 万行达标 |
| M3 抽奖核心 | 轮次四步 + 池快照 + commit-reveal + 4 模式大屏 + 预览 + 样式系统 | 现场闭环可演示 | 公平性统计测试过；U3 E2E 过；性能达标 |
| M4 领奖与治理 | 核验/弃奖/补抽/台账/回看/审计页/备份自愈/降级全矩阵/健康检查 | 五阶段全闭环 | 混沌演练过；DoD 前置项过 |
| M5 迁移与交付 | 迁移工具 + 四册文档 + 安装包 + 40 项 UAT | 正式发布 | DoD 全绿 |

## 21. 旧系统数据迁移（v1.4.1 → Lottery-RS）

### 21.1 迁移输入

| 来源 | 内容 | 说明 |
|------|------|------|
| v1.4.1「数据备份」导出 JSON | 12 张表全量（participants 含 AES-GCM 密文手机号，可能带备份口令） | 首选 |
| 名单 Excel（.xlsx） | 通用兜底 | 次选 |
| 迁移映射 | §21.2 | — |

### 21.2 字段映射表

| 旧（Dexie） | 新（SQLite） | 转换规则 |
|-------------|---------------|----------|
| participants.name/department/employeeId/weight/tags/sortOrder/participantType | participant 同名列 | employeeId→staff_no；participantType internal/external→ptype 0/1 |
| participants.phone（密文） | phone_enc/phone_mask | **用旧盐派生密钥解密 → 立即以新主密钥重加密 → 明文零落盘**；解密失败行标 key_mismatch（D4） |
| participants.isBanned | status=1 | — |
| participants.fixedPrizeId | staff_prize_rule(rule_type=1) + reason="旧系统内定迁移" | 审计记录 MIGRATION_RUN |
| participants.excludedPrizeIds[] | staff_prize_rule(rule_type=2) | 逐条展开 |
| prizes | prize（库）+ 自动建"默认活动"绑定 activity_prize（total_qty=count+remaining 中较大者） | remaining/count 口径合并报告 |
| records | win_record（seq 按轮内重排；drawTime→draw_time；operator→drawn_by） | randomSeed 无法映射新 seed 结构 → 存入 detail 备查；claimCode→claim_code；sysStatus=1→claim_status=3 |
| records.claimed/claimedAt/claim_operator | 同名列 | — |
| users/roles | sys_user/role | passwordHash（PBKDF2）不迁移 → **全部用户强制重置密码**（默认随机初始密码，首登改密） |
| settings/log/dicts/sensitiveWords/helpArticles | setting/audit_log/dict_item/sensitive_word/help_article | 旧 logs 迁入 audit_log 时 prev_hash 接续创世链（detail 标 migrated） |
| activities | activity（styleConfig→style_config，drawMode→draw_mode） | — |

### 21.3 迁移流程与报告

```
选择文件 →（可选口令解密）→ Schema 校验 → 预检（行数/异常行/口径冲突清单）
→ 事务导入（含解密重加密）→ 校验报告（各表新旧行数对比 + 20 行抽样 diff + key_mismatch 清单）
→ 用户确认报告后才落库 → 审计 MIGRATION_RUN
```

失败策略：任何阶段异常整体回滚（E5009），绝不半库迁移。

## 22. 验收标准（DoD，可勾选）

**红线**

- [ ] CI 禁词 grep 零命中（Math.random / localStorage 业务写 / unwrap / DEFAULT_SALT…）
- [ ] audit_log 触发器 + 链校验 100% 发现篡改；业务与审计同事务
- [ ] 手机号明文仅出现在两处（导入解析、双权限导出），且都有审计
- [ ] 主密钥 keyring；源码/产物内零硬编码盐与密钥
- [ ] 预览与大屏渲染一致性 E2E 通过（U3）
- [ ] 全站中文错误文案含"下一步"（U1）；全局单提示（U2）
- [ ] 抽奖动画不参与结果计算（F2）：同 seed 重放一致

**闭环**

- [ ] R1–R10 逐条验收：弃奖补抽、四步流程、池快照、commit-reveal 验证页、名额派生、内定披露、台账导出、损坏自愈、活动池隔离、WebView 基线
- [ ] 五阶段流程图（§2.4）全路径人工走通一遍

**质量**

- [ ] cargo test 全绿；core 覆盖 ≥85%；χ² 公平性通过
- [ ] kill -9 恢复矩阵四时点通过；降级 D1–D12 演练通过
- [ ] 性能预算全部达标（§6.3、§19.6）
- [ ] antd ≤350KB gzip / lucky vendor ≤60KB / 安装包 ≤15MB
- [ ] 迁移工具跑通 v1.4.1 真实备份一份（含密文手机号重加密验证）
- [ ] 四册文档 + 模块 AGENTS.md + worklog 完整；40 项 UAT 打勾留档

---

# 附录

## 附录 A · 历史教训 → 本次红线映射（全部来自旧版实证）

| 旧版教训 | 本次机制 |
|----------|----------|
| v1.2.0 浏览器缓存旧 zip，被迫以"版本号文件名"绕过 | 桌面安装包天然无缓存问题；产物附 SHA256SUMS |
| `DEFAULT_SALT` 硬编码于前端源码 | 红线 T3：keyring + 恢复码，禁词 grep 兜底 |
| Math.random 禁用靠人工约定 | 红线 T1 + CI 禁词 + 统计测试证明 |
| localStorage 存业务数据的诱惑 | 红线 T2 + 键白名单 |
| IndexedDB 被"清除浏览器数据"抹掉 | SQLite 单文件资产 + 多副本备份 + 自愈 |
| 操作日志只增靠代码约定 | DB 触发器 RAISE + 哈希链（红线 A1） |
| v1.4.1 主题预览无效三根因（变量遮蔽/派生缺失/启动不应用） | 单写者主题架构 + 全色阶派生 + 启动即应用 + 预览同链路 E2E（U3） |
| Vue reactive Proxy 跨结构化克隆崩（DataCloneError） | 红线 T4：IPC 只传 serde 纯 JSON |
| 中奖双弹窗 + "备份成功"toast 噪音 | 红线 U2：唯一结果层 + 静默备份 |
| Element Plus el-pagination 弃用属性破坏升级 | 依赖版本锁定 + 组件 API 白名单文档化 |
| Dexie 隐式迁移无守卫 | 显式迁移器 + 失败阻断启动（红线 T5） |

## 附录 B · 联网调研与官方文档参考

**业务闭环调研（2026-12 检索）**

1. 云互动《年会抽奖环节：五个容易出错的点与配置建议》——发放核销、未领取留存、对账：https://www.yunhudong.cn/industry/1835.html
2. 云互动《抽奖设置》——核销码/邮寄发放：https://www.yunhudong.cn/set/161.html
3. 云互动《年会大屏互动功能清单》——多活动配置与名单实践：https://www.yunhudong.cn/industry/1833.html
4. Hi 现场《年会大屏抽奖怎么设置才公平》——公开池/公示/弃权当众补抽/可追溯：https://www.hixianchang.com/info/article-54834.html
5. RandomSelect《可验证公平抽奖指南》——冻结名单池、审计链四件套、Math.random 之弊：https://randomselect.net/zh/blog/ke-yanzheng-de-gong-ping-chou-jiang-yan-zheng-zhinan
6. 手感互动《抽奖功能白皮书》——四步流程控制（准备/开奖/有效/作废）：https://www.shougan.net/docs/knowledge/whitepaper/lucky-draw
7. 华企号《年会抽奖系统功能介绍》——中奖名额释放、内定/中奖率设置的滥用风险：https://www.huaqihao.com/yuanyuzhou/535.html
8. CSDN《Year-End Lucky Draw》——同类产品以客户端打包解决运行环境问题：https://blog.csdn.net/m0_64000959/article/details/157203846

**官方文档（执行时必须先读对应部分）**

9. rusqlite（bundled 特性、参数绑定、迁移实践）: https://docs.rs/crate/rusqlite/
10. Tauri 2（架构/进程模型/权限 capabilities/打包）: https://tauri.app/ 与 https://v2.tauri.app/
11. Ant Design 5（按需、zh_CN、主题 token/CSS-in-JS 静态提取）: https://ant.design/docs/react/customize-theme 、https://ant.design/docs/react/i18n
12. lucky-canvas（多包结构与 LuckyWheel/LuckyGrid 文档）: https://github.com/buuing/lucky-canvas 与 https://lucky-canvas.com/
13. argon2 / aes-gcm / keyring / tracing crates：https://docs.rs/

## 附录 C · 术语表

| 术语 | 含义 |
|------|------|
| 轮次（round） | 某活动下针对一个奖项的一次四步开奖单元 |
| 名单池快照（pool snapshot） | 冻结时定格的参与成员与权重（不可变） |
| commit-reveal | 开奖前公示种子哈希、开奖后公开种子以供复算的公平性协议 |
| 四步开奖 | 准备（冻结）→ 开奖 → 有效确认 / 作废（不占名额） |
| 台账 | 中奖→领取/弃奖/作废的全量对账清单 |
| 恢复码 | keyring 不可用时解出主密钥的一次性展示凭证 |
| 派生剩余名额 | 由中奖记录实数计算的剩余量（不落库） |
| 软删除/回收站 | status=2 的名单可 30 天内恢复，物理删除独立授权 |

---

---

## 附录：实机反馈轮变更（2026-12-24，以本附录覆盖正文对应条目）

- **库表**：V4 新增 `media_asset(kind, mime, data, updated_by, updated_at)`；kind ∈ `stage_background|bgm|sfx_spin|sfx_win`；图片 ≤2MB、音频 ≤3MB，校验文件头。
- **命令**：`stage_assets_get`（免令牌）、`media_set`/`media_remove`（`setting:edit`）、`client_log`（免令牌，限量）、`diag_export`（`ops:view`）、`window_fullscreen|window_is_fullscreen|window_minimize|window_to_tray|app_exit|display_present`。
- **变更**：`data_reset` 增加 `admin{username,password}`，须为启用的 admin 角色；失败审计 `ADMIN_VERIFY_FAILED` 并计入锁定。
- **设置键**：`display.sfx_enabled`（默认开）、`display.sfx_theme`（classic|electronic|drum）。
- **事件**：`window://close-requested`、`display://assets`。
- **输入约束**：工号 `[A-Za-z0-9_.-]{1,32}`；姓名/部门 ≤50 且不含 `< > ; " ` \ { } =`。

## 附录：0.2.1 变更（2026-12-24，以本附录覆盖正文对应条目）

- **权限**：内置 operator 不含 `setting:edit`；内置角色权限启动时与程序版本同步。`prize_page` 允许 `prize:manage` 或 `activity:edit`。
- **账号**：`auth_change_password` 旧密码错误计入登录锁定。
- **轮次**：`confirm` 事务内复算校验，不一致返回 E4008 且保持待确认；补抽轮 `remainingQty` 包含弃奖名额；`ActivityPrize` 增加 `redrawQty`。
- **数据重置**：存在开奖中/待确认轮次时返回 E1005。
- **设置键**：新增内部键 `help.builtin_version`（不在设置页展示）。
- **界面**：控制台与向导第 8 步顶部增加下一步引导；“整场复算校验”；中奖核验、抽奖回看增加公平性报告导出。

## 附录：打包目标变更（2026-12-24，覆盖 §0.4 / §15.5 相应内容）

- macOS 只出 Intel x86_64 包（`macos-15-intel` 构建）；Apple 芯片经 Rosetta 2 运行。

## 附录：0.2.2 变更控制（2026-12-25，第二轮实机反馈）

- 内定：须在活动名单池内；冻结/开始时校验可达性并拒绝（E1005，不含人员信息）；同一奖项已兑现的内定不再重复指定。算法与 `ALGO_VER` 不变。
- 新增设置 `display.show_round_info`；新增命令 `stage_view_set`（`lottery:draw`，仅两个显示开关）。无库表迁移。
- 大屏转盘改为传统红金样式（自绘 SVG，未引入 lucky-canvas）。
- 现场模式取消底部按钮栏，改悬浮自动隐藏；移除“独立预览窗口”入口；菜单与预览可收起。
- 抽奖向导前五步必填拦截。

## 附录：0.3.0 变更控制（2026-12-25，业务方确认）

- **轮次与奖项**：一个奖项只能有一个未作废的抽人轮次或抽奖品场次；剩余与弃奖名额走补抽（覆盖正文允许同一奖项多轮的描述）。
- **抽奖品玩法**：新增迁移 V5（`prize_game`、`prize_game_item`、`prize_game_turn`）与 `draw_round.kind=2` 容器轮次。开场承诺 `SHA256("game-v1" ‖ 种子 ‖ 场次 ‖ 各奖项签数 ‖ 空签数)`；签一次洗好，第 k 人拿第 k 张（`g1-tickets-chacha20`）。空签数量可配，默认 0；每人一次；默认排除已中奖者；不支持内定。命令 `game_open/turn/close/void/latest/candidates`。
- **投屏**：默认第二块屏幕（`display_monitors`），单屏先询问。
- **大屏**：不展示草稿轮次与状态词；作废有说明；公示码显示前 8 位（全值在控制台与报告）；本轮累计名单与全场榜单（`honor_roll`、事件 `display://board`）。
- **动画**：转盘阻尼回摆，停点离分界线 ≥8°；扇区/格子按剩余签数分配；抽人滚动用真实候选姓名。
- **操作**：“冻结+开始”合并为“开始本轮”，“收束+确认”合并为“公布完毕”。

## 附录：0.3.1 变更控制（2026-12-25，业务方反馈）

- **内定呈现**：中奖核验、抽奖回看、领奖台账、数据浏览及下发界面的数据不再带内定标记；内定名单仅在“高级设置”中向 `strategy:fixed` 账号列出。公平性报告披露与审计链不变（F3）。数据浏览移除 `staff_prize_rule` 表与 `win_record.is_fixed` 列。
- **向导**：增加“中奖核验”“抽奖回看”两步（覆盖 0.2.x 的八步描述）。
- **现场登记（FR-04）**：取消独立菜单与 `/admin/quick-register`（覆盖 §16.1），改为“名单池”与抽奖控制台内的“临时来人登记”，登记后直接加入本活动名单池。
- **移除无界面入口的命令与残留**：`app_hello`、`auth_me`、`participant_get`、`round_get`（命令层对外）、`window_open` 的预览窗口类型（覆盖 §10.2 相应行）。
- **未处理**：`participant_sort`、`activity_prize_sort`（FR-03 拖拽排序等）后端已有而界面从未提供，待业务方决定补界面还是删除。

## 附录：0.4.0 变更控制（2026-12-26，业务方确认“内定披露保留、拖拽排序补界面、按需求核对缺项与重复项”）

**补齐**
- 名单与活动奖项拖拽排序（FR-03 / FR-05）。排序只在传入行之间重排位置，分页下不会打乱其它页；活动奖项顺序即开奖引导的默认顺序。
- 名单池支持按人员类型加入（FR-06 按参与者类型筛选）。
- 中奖核验支持勾选后批量核销（FR-15）。
- 抽奖向导新增第 11 步“收尾归档”（§2.4 收尾环节）；第 1 步提供旧系统迁移入口，第 3 步可修改所选活动。
- 首页分“业务功能 / 系统与维护”两组快捷入口；非业务菜单不另做第二个向导。

**删除（界面上无效果或重复，覆盖正文对应条目）**
- 设置项 `display.title`、`style.preset`、`display.show_photo`、`data.recycle_keep_days`（无任何读取方；大屏标题与样式预设以活动的“大屏样式”为准）。
- 奖项“解锁提示”（FR-05）：从未有输入与展示入口，从命令参数与 DTO 移除；库列按 T5 保留。
- 角色编辑器隐藏未生效权限码（`display:control`、`activity:export`、`strategy:edit`、`backup:clear`、`menu:manage`、`ops:operate`）；47 个权限码仍保留在 core。
- 首页“首次使用四步”卡片（FR-25，与抽奖向导重复）。
- “中奖核验”页的公平性报告按钮（保留在“抽奖回看”与“收尾归档”）。

**确认不做**
- 主窗口关闭 Tauri 拖放接管（`dragDropEnabled: false`），否则 Windows 上页面内拖拽与拖文件导入无效。

**确认不做（续）**
- 菜单管理（FR-02 子项）、策略预设模板与策略对比页（FR-06 子项）、多场对比（FR-17 子项）、审计时间轴视图（FR-18 子项）：对现场操作没有作用，且增加理解成本。
