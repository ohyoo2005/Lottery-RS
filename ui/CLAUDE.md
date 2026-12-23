@AGENTS.md

# Claude Code 补充
- 改完前端先 `npm run typecheck && npm run lint && npm test`；涉及打包体积的改动再跑 `npm run build` 看 gzip 数字。
- 需要新 antd 组件时，先检查设计文档 §17.1 白名单，不在白名单内先向用户说明体积影响。
- 页面改动跑 `npm run e2e`，并查看 `test-results/shots/` 截图。
