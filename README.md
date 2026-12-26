# Lottery-RS · 企业年会抽奖系统（Rust 重写版）

Rust + SQLite + Tauri 2 桌面应用。离线单机、数据落单文件 SQLite、公平性可验证（commit-reveal + 名单池快照）、审计哈希链。当前版本 **0.4.0**。

## 功能概览
十一步抽奖向导（配置→开奖→核验→回看→收尾归档）· 临时来人登记 · 开奖“下一步”引导 · 抽人轮次（一个奖项一轮，余额走补抽）· 抽奖品玩法（含“谢谢参与”、不放回、可复算）· 默认投第二屏幕 · 本轮累计与全场中奖榜单 · 确认前自动复算与整场校验 · 公平性报告导出 · 投屏/全屏放映 · 带阻尼的大转盘 / 九宫格 / 老虎机 · 现场显示开关 · 可配置背景图与音效 · 托盘与关闭确认 · 名单/奖项/活动管理（拖拽排序、按人员类型加入名单池） · 中奖核验（含批量核销）与回看 · 账号与角色 · 审计与备份 · 旧系统迁移 · 诊断包导出。

## 下载与安装
| 系统 | 安装版 | 绿色版 |
|------|--------|--------|
| Windows x64 | NSIS `.exe` | `.zip` |
| macOS Intel（Apple 芯片经 Rosetta 2） | `.dmg` | `.zip`（`.app`） |
| Linux x86_64 | `.deb` / `.rpm` | `.AppImage` / `.tar.gz` |

从 GitHub Releases 页面下载（未发布时见 Actions 的 Release 工作流产物）。安装包未做代码签名，校验与放行方法见 [解压必读](docs/解压必读.md)。

## 文档索引

| 读者 | 文档 | 内容 |
|------|------|------|
| 安装者 | [解压必读](docs/解压必读.md) | 安装包清单、校验、首次启动、升级 |
| HR / 行政 | [快速入门指南](docs/快速入门指南.md) | 筹备、开奖、核验流程与 40 项验收清单 |
| 测试人员 | [用户测试报告](docs/用户测试报告.md) | 测试用例与反馈模板 |
| 测试人员 | [测试数据](docs/testdata/README.md) | 虚构名单与旧系统备份样例 |
| IT 运维 | [运维手册](docs/运维手册.md) | 备份、恢复、健康检查、错误码 |
| IT 运维 | [降级矩阵](docs/降级矩阵.md) | 故障场景与降级行为、数据保护 |
| 开发 | [设计文档](docs/design/Lottery-RS-design.md) | 权威设计（文末附录覆盖正文） |
| 开发 | [代码维护指南](docs/代码维护指南.md) | 架构、常见改动、发版 |
| 开发 | [扩展设计](docs/扩展设计.md) | 扩展点与不扩展清单 |
| 业务 / 开发 | [待验证清单](docs/design/pending-validation.md) | 存疑项与处理结论 |
| 管理 | [DoD 验收清单](docs/DoD验收清单.md) | 交付项完成状态 |

## 模块

| 目录 | 职责 | 说明 |
|------|------|------|
| `crates/core` | 领域层（零 Tauri / SQLite 依赖） | [README](crates/core/README.md) · [AGENTS](crates/core/AGENTS.md) |
| `crates/repo` | 数据层与迁移 | [README](crates/repo/README.md) · [AGENTS](crates/repo/AGENTS.md) |
| `crates/ipc` | 命令层与权限守卫 | [README](crates/ipc/README.md) · [AGENTS](crates/ipc/AGENTS.md) |
| `src-tauri` | 桌面应用壳 | [README](src-tauri/README.md) · [AGENTS](src-tauri/AGENTS.md) |
| `ui` | React 前端 | [README](ui/README.md) · [AGENTS](ui/AGENTS.md) |
| `scripts` | 红线扫描与辅助脚本 | [README](scripts/README.md) · [AGENTS](scripts/AGENTS.md) |
| `docs` | 设计与交付文档 | [README](docs/README.md) · [AGENTS](docs/AGENTS.md) |

工程总规范：[AGENTS.md](AGENTS.md) · 进度记录：[worklog.md](worklog.md)

## 开发

```bash
cargo test --workspace --exclude lottery-rs          # Rust 三层
cd ui && npm ci && npm test && npm run build         # 前端
cd ui && npm run e2e                                 # 端到端（模拟 Tauri 接口，需 Chrome）
npx --prefix ui tauri dev                            # 桌面应用（需 Tauri 2 前置依赖）
```

完整验证命令与发版流程见 [AGENTS.md](AGENTS.md) §6、§7。

## 许可

MIT
