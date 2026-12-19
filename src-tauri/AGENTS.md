# src-tauri · Tauri 应用壳

**职责**：窗口（管理端/大屏/预览，§7.2）、生命周期、系统能力、托盘、命令注册。**不放业务逻辑。**

## 硬约束
- `capabilities/` 最小权限：当前仅 `core:default`；需要文件对话框、窗口控制等再按需追加，并在 `worklog.md` 记录理由。
- CSP 在 `tauri.conf.json` 中收紧（默认仅 self + data/blob 图片音频）；禁止放开 `unsafe-eval` 与外链。
- 启动期（迁移/密钥初始化）失败允许直接退出并弹原生错误框（§11.3）；运行期命令 panic 不得带崩进程。
- 无任何自动外联（NFR-11）。

## 构建
- 包名 `lottery-rs`，被 workspace `default-members` 排除（需系统 WebView）。Windows：`cargo check -p lottery-rs`；打包：`npx --prefix ui tauri build --bundles nsis`。
- Linux 本地检查需先装 `libwebkit2gtk-4.1-dev` 等依赖（见 Tauri 官方前置条件）。
- 图标：`icons/` 未提交时 CI 用 `ui/app-icon.png` 经 `tauri icon` 生成占位图标；**正式图标就绪后提交 `src-tauri/icons/` 并替换 `app-icon.png`**。

## 现状（M0）
仅注册 `app_hello_cmd` 用于连通性验证；主窗口 1280×800。
