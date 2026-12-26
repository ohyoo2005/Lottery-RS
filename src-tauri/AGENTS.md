# src-tauri · Tauri 应用壳

**职责**：窗口（管理端/大屏，§7.2）、生命周期、系统能力、托盘、命令注册。**不放业务逻辑。**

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

## 模块
`main.rs`（启动：开库自愈 → 迁移 → `boot`；命令注册；致命错误框；定时备份检查）· `window.rs`（托盘、关闭确认、全屏/最小化）· `keystore.rs`（系统凭据库）· `prep.rs` / `round.rs` / `ops.rs` / `admin.rs` / `m5.rs` / `stage.rs`（按组纯转发）。

## 约定
- 命令体只转发；`token` 由前端传入，`now` 由壳层注入。事件仅在事务成功后广播。
- 大屏窗口不持有令牌；新增窗口须同步 `capabilities/default.json`。创建窗口用异步命令（Windows 同步创建可能死锁）。
- `round_confirm` 提交后才触发自动备份，失败只发 `system://degraded`，不得回滚已确认轮次。
- panic hook 只记文件名与行列号。

- `display_monitors` 返回屏幕数（镜像算一块）；`window_open` 只开大屏窗口，放到管理窗口不在的那块屏幕。
- `game_*`、`honor_roll` 在 `src/game.rs`，只转发；盘面变化广播 `draw://state`，榜单由管理窗口经 `display://board` 推送。
- 主窗口配置 `dragDropEnabled: false`：Tauri 默认接管拖放会让 Windows WebView2 里的页面内拖拽（排序）和拖文件导入失效。
