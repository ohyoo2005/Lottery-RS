@AGENTS.md

# Claude Code 补充
- 本 crate 可在装好 Tauri 系统依赖的 Linux 上编译：改动后跑 `cargo clippy -p lottery-rs --all-targets -- -D warnings`。Windows/macOS 专属路径（keyring 后端）无法在 Linux 验证，需如实告知用户。
- 不要手改 `gen/`（Tauri 生成物，已 gitignore）。
