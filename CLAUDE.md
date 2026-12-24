@AGENTS.md

# Claude Code 专用补充

- 开工前先读 `worklog.md` 了解当前阶段（S0–S6 / M0–M5），再读目标模块目录下的 `AGENTS.md` 与 `README.md`。
- 设计文档很长（1800+ 行）：按章节号检索（如 §9.2 轮次状态机、§10 API 全表、§11.2 错误码、§14 降级），不要整篇加载。
- 界面改动须跑 `npm run e2e` 并查看 `ui/test-results/shots/` 截图。
- 改动前先写测试；改完跑 AGENTS.md §6 的全套验证命令，贴出结果再宣称完成。
- 红线发生冲突时停下来问用户，不要自行折中。
- 提交信息遵循 Conventional Commits；不要提交 `*.db`、`target/`、`node_modules/`、`ui/dist/`。
