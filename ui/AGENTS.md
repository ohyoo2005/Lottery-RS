# ui · 前端（React 18 + TS strict + Ant Design 5）

页面清单见设计文档 §16.1；按需集成规范见 §17。

## 目录
`src/api/`（invoke 封装：包络解包、错误映射、E1002 跳登录）· `src/pages/` · `src/components/` · `src/gen/`（**构建生成，禁止手改**）· `src/display/`（大屏舞台）· `src/utils/`。

## 硬约束
- **T1/T2**：禁 `Math.random()`、禁 `localStorage/sessionStorage.setItem` 存业务数据（ESLint 已拦截；UI 偏好键需白名单并行内标注 `redline-ok`）。
- **T4**：invoke 入参必须是纯 JSON；禁止传响应式代理对象。
- antd 只允许**具名导入**（`import { Button } from 'antd'`）；禁止 `import antd from 'antd'`；图标从 `@ant-design/icons/es/icons/...` 点位导入；新增组件须过体积评审（预算 antd ≤350KB gzip，总 JS ≤900KB gzip）。
- 大屏动画用 React+CSS/SVG 自实现（转盘见 `display/Wheel.tsx`，样式参考 lucky-canvas），未引入该库（PV-31）；如要引入须先做体积评审。
- **U3**：大屏窗口（`#/display`）与控制台内嵌预览渲染同一 `display/Stage`；样式解析在 Rust 侧，前端不自行解析。
- 全站简体中文；错误提示含“下一步”；全局同一时刻只一个模态结果层（U2）。
- JS 基线 ES2020；CSS 禁 `:has()`、container queries（§16.4）。

## 命令
`npm run typecheck | lint | test | build | e2e`；开发 `npm run dev`（Tauri 固定端口 1420）。

## 结构
- 启动流程（`App.tsx`）：启动信息 → 首次运行凭据 → 恢复码 → 登录 → 强制改密 → 主页壳（`Home.tsx`：按有效权限过滤菜单、隐私声明闸门、降级横幅、数据库自愈确认）。
- `api/`：`client`/`envelope`（包络）、`session`（令牌与权限仅内存）、`theme`（主题单写者）、`idle`（空闲锁屏）、`shell`（窗口），其余按命令组 `prep/round/ops/admin/m5`。
- `pages/`：Dashboard、Wizard（抽奖配置）、Participants、Prizes、Activities、Lottery（抽奖控制台）、History、Records（中奖核验）、Audit、Ops、Migrate、Settings、StyleTab、Dicts、Sensitive、Users、Help、Display（大屏窗口）。
- `components/`：LiveStage、GamePanel（抽奖品操作）、StageControls、CloseConfirm、ErrorBoundary、DataResetModal、MediaSettings、RegisterModal（临时来人登记）、CloseStep（向导收尾归档）、useRowDrag（表格拖拽排序）、SearchBox。
- `display/`：`Stage.tsx` 是大屏与预览唯一舞台（U3，有源码级测试），按 1280×720 缩放；`GameStage.tsx` 抽奖品盘面，`Wheel.tsx` 阻尼转盘，`Spinners.tsx` 姓名滚动/九宫格/老虎机，`HonorBoard.tsx` 全场榜单，`motion.ts` 纯计算（阻尼曲线、扇区与格子分配、停点，有单测）；`useControls.ts` 控制操作按钮自动隐藏。
- `utils/`：drawGuide、validators、pagination、errors/globalErrors、files、image、useAsync、auditLabels、askReason（填理由弹窗）、report（公平性报告与台账导出）、rowOrder（拖拽换位，有单测）。

## 约定
- 抽奖向导共十一步，前五步必填（`Wizard.tsx` 的 `requiredDone`），第 9～11 步（核验、回看、收尾归档）选定活动即可进；新增必填项须给出中文提示。
- 内定名单默认不渲染，只在“高级设置”弹窗里列出；其他页面、列表、大屏不标记内定。
- 前端不自行实现权限继承与错误文案；直接展示后端 `msg`。设置取值范围以后端为准。
- 过滤输入走 `validators.ts`（会提示用户）；读取失败要提示，不静默。
- 危险操作（恢复/重置）要求键入确认词，重置另需管理员密码；恢复后重新登录。
- 单元测试只测纯函数（无 jsdom）；页面行为用 `e2e/`（`mock.ts` 模拟 IPC，`setData` 模拟状态推进）。
