# ui · 前端（React 18 + TS strict + Ant Design 5）

页面清单见设计文档 §16.1；按需集成规范见 §17。

## 目录
`src/api/`（invoke 封装：包络解包、错误映射、E1002 跳登录）· `src/pages/` · `src/components/` · `src/gen/`（**构建生成，禁止手改**）· `src/vendor/lucky/`（lucky-canvas 核心裁剪 + `VENDOR.md`）。

## 硬约束
- **T1/T2**：禁 `Math.random()`、禁 `localStorage/sessionStorage.setItem` 存业务数据（ESLint 已拦截；UI 偏好键需白名单并行内标注 `redline-ok`）。
- **T4**：invoke 入参必须是纯 JSON；禁止传响应式代理对象。
- antd 只允许**具名导入**（`import { Button } from 'antd'`）；禁止 `import antd from 'antd'`；图标从 `@ant-design/icons/es/icons/...` 点位导入；新增组件须过体积评审（预算 antd ≤350KB gzip，总 JS ≤900KB gzip）。
- lucky-canvas：**只 vendor JS 核心的 LuckyWheel/LuckyGrid**，禁止安装 `@lucky-canvas/vue|react` 整包。
- **U3**：`/display` 与 `/display?mock=1` 渲染同一 `<LuckyStage>`；样式解析在 Rust 侧，前端不自行解析。
- 全站简体中文；错误提示含“下一步”；全局同一时刻只一个模态结果层（U2）。
- JS 基线 ES2020；CSS 禁 `:has()`、container queries（§16.4）。

## 命令
`npm run typecheck | lint | test | build`；开发 `npm run dev`（Tauri 固定端口 1420）。

## 启动与会话（M1 起）
启动流程（`App.tsx`）：启动信息 → 首次运行凭据展示 → 恢复码 → 登录 → 强制改密 → 主页壳。`api/session.ts` 令牌与有效权限**仅内存**；`can(perm)` 只做集合判断（继承由后端展开）。`src/gen/` 由 `gen_constants` 生成。
前端不得自行实现权限继承、错误文案等业务规则：错误文案直接展示后端 `msg`。

## M2 新增
- `src/api/prep.ts`：筹备类命令的类型化封装（令牌显式传入；xlsx/图片 base64）。新增后端命令必须同步此文件。
- `src/pages/`：Participants / Prizes / Activities（含奖项绑定、名单池、策略三个标签页）/ Settings / Dicts / Sensitive / Help；`Home.tsx` 按**有效权限**过滤菜单，页面用 `React.lazy` 按需加载（前端 JS 预算 gzip ≤900KB）。
- `src/api/theme.ts` 是主题**单写者**：设置页保存、登录后加载都走 `applyTheme`，`main.tsx` 的 `ConfigProvider` 订阅（§16.2）。
- `src/api/idle.ts`：空闲锁屏（PV-13）；`src/utils/`：文件下载/base64、图片压缩（≤64KB）、`usePagedList`/`act`/`showError`。
- 设置页的取值范围只是输入提示，**以后端 `core::settings` 为准**；错误一律展示后端 `msg`（红线 U1/U2）。
- 无 jsdom：当前只测纯函数（`utils`、`api`）；页面级交互测试随 M3 引入 testing-library 后补。

## M3 新增
`display/Stage.tsx` 是大屏与预览**唯一**的舞台组件（红线 U3，有源码级测试）；动画禁止 `Math.random`。`pages/Display.tsx` 为大屏窗口页，数据来自 `display://cfg` 事件。

## M4 新增
`pages/{Records,Audit,Ops}.tsx` + `api/ops.ts`。恢复成功后必须重新登录（会话随备份回退）；危险操作（恢复/重置）一律要求键入确认词且文案含下一步。

## M5 新增
`pages/Migrate.tsx`（先预检后正式迁移）、`api/m5.ts`；`Home.tsx` 含隐私声明闸门与 `system://degraded` 横幅；`Lottery.tsx` 含 D11 恢复向导（不得自动处理未完成轮次）。

## PV 加固轮新增（2026-12-23）
- 页面：`Users`（账号与角色，用 `PERMISSION_LABELS`）、`StyleTab`（大屏样式）、Migrate 高级项（盐/迭代次数）、Ops 选择目录。
- `utils/files.downloadBase64` 优先原生另存为，失败回退浏览器下载；`Stage` 帧率低自动简化模式。
- `Home` 把 `sysAlerts` 并入降级横幅。仍禁止 localStorage 存业务数据、禁止 `Math.random()`。
- 新页面：`Dashboard`（首页）、`QuickRegister`（现场登记）、`History`（抽奖回看）。

## 实机反馈轮（2026-12-24）
- 页面 `Wizard`；组件 `LiveStage/StageControls/CloseConfirm/ErrorBoundary/DataResetModal/MediaSettings`；`api/shell.ts`。
- 舞台按 1280×720 设计尺寸缩放（`display/layout.ts`），超高内容整体缩小。
- 输入框用 `utils/validators.ts`；列表用 `utils/pagination.ts`；错误上报 `utils/errors.ts`。
- E2E：`e2e/`（`mock.ts` 模拟 IPC，新增命令若返回对象或数组须补 FIXTURES），`npm run e2e`。

## 0.2.1（2026-12-24）
- `utils/drawGuide.ts`：开奖“下一步”提示条。
- 输入过滤会经 `setRejectNotifier` 弹提示（`main.tsx` 装载）；新增过滤函数走 `strip`。
- E2E 用 `setData` 模拟状态推进。
