# src-tauri · Tauri 应用壳

**职责**：窗口（管理端/大屏/预览，§7.2）、生命周期、系统能力、托盘、命令注册。**不放业务逻辑。**

## 硬约束
- `capabilities/` 最小权限：当前仅 `core:default`；需要文件对话框、窗口控制等再按需追加，并在 `worklog.md` 记录理由。
- CSP 在 `tauri.conf.json` 中收紧（默认仅 self + data/blob 图片音频）；禁止放开 `unsafe-eval` 与外链。
- 启动期（迁移/密钥初始化）失败允许直接退出并弹原生错误框（§11.3）；运行期命令 panic 不得带崩进程。
- 无任何自动外联（NFR-11）。

## 构建
- 包名 `lottery-rs`，被 workspace `default-members` 排除（需系统 WebView），检查用 `cargo clippy -p lottery-rs --all-targets -- -D warnings`；打包：`npx --prefix ui tauri build --bundles nsis`。
- Linux 本地依赖：`libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev libdbus-1-dev`（CI 的 `shell` 任务同款）。
- 图标：`icons/` 已提交**占位图标**（由 `ui/app-icon.png` 经 `npx tauri icon` 生成，仅桌面端）；**正式图标就绪后替换 `ui/app-icon.png` 并重新生成**。
- keyring 3.x 无默认后端，`Cargo.toml` 已按平台显式开启；条目账号固定为 `master-key`。

## 现状（M1）
已注册 `app_hello_cmd`、`app_boot_info`、`app_ack_first_run`、`key_recover`、`auth_login|logout|me|change_password`；`setup()` 负责开库 → 迁移 → `boot::boot`。命令体只转发，业务在 core/repo。

## M2 新增
`src/prep.rs`：筹备类 47 个命令的纯转发层（`token` 由前端传入，`now` 由壳层注入）；新增命令后须在 `main.rs` 的 `generate_handler!` 里注册 `prep::<name>`。

## M3 新增
`round.rs`：轮次命令转发、事件广播（仅在事务成功后）、`window_open`。大屏窗口不持有令牌；新增窗口须同步 `capabilities/default.json`。

## M4 新增
`ops.rs`：运维类命令转发。启动流程用 `sys::open_with_recovery`；`round_confirm` 事务提交后才触发自动备份，失败仅发 `system://degraded`，不得回滚已确认的轮次。

## PV 加固轮新增（2026-12-23）
- 启用 `tauri-plugin-dialog`（capabilities 含 `dialog:default`）；命令 `save_file`、`pick_folder`。
- `fatal_dialog`：启动致命错误写 `startup-error.log` 并弹原生框；每 30 分钟线程检查过期自动备份并发 `system://degraded`。
- 新增转发：`admin.rs`、`ops.rs`（alerts）、`m5.rs`（migrate opts）。真机需验证三平台对话框行为。

## 实机反馈轮（2026-12-24）
- `window.rs`：托盘（feature `tray-icon`）、关闭确认（2 秒内两次 X 强退）、全屏/最小化命令；主窗口销毁即退出进程。
- `stage.rs`：素材与诊断命令转发。`window_open` 为 async（同步创建窗口在 Windows 可能死锁，待真机确认）。
- panic hook 只记文件名与行列号。
