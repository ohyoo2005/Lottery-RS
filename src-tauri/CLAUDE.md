@AGENTS.md

# Claude Code 补充
- 本沙箱通常没有 WebKitGTK，无法本地编译本 crate；改动后至少保证 `cargo fmt` 通过，并明确告知用户“壳未在本地编译，需 CI/Windows 验证”。
- 不要手改 `gen/`（Tauri 生成物，已 gitignore）。
