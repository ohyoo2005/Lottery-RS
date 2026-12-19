@AGENTS.md

# Claude Code 补充
- 写 DDL 前先读设计文档 §8.3；不要凭记忆建表。迁移文件一经提交即视为冻结。
- 改动后跑 `cargo test -p lottery-repo`；涉及 SQL 的改动同时检查参数绑定。
