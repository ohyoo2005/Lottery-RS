@AGENTS.md

# Claude Code 补充
- 本 crate 是整个系统的“真相源”，改 `ErrorCode`/常量后务必跑 `cargo test -p lottery-core`。
- 新增领域逻辑一律先写单测；不要为了方便引入 `rusqlite`/`tauri` 依赖。
