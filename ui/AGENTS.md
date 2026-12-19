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

## 现状（M0）
Vite + React + antd `zh_CN` 骨架；`api/envelope.ts`（含单测）、`api/client.ts`；`App.tsx` 调用 `app_hello_cmd` 验证 IPC。
