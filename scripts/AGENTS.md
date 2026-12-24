# scripts · 工程脚本

| 脚本 | 作用 |
|------|------|
| `redline-grep.sh` | 红线禁词扫描（T1/T2/T3/A1）。命中即非零退出；CI 的 `redline` 任务调用 |

## 规范
- Bash 脚本以 `set -uo pipefail` 开头，路径基于脚本自身定位（`cd "$(dirname "$0")/.."`）。
- 新增红线规则必须同时做一次“故意违规 → 脚本失败”的负向验证。
- 豁免只允许行内 `redline-ok` 标注，且须在评审中说明理由。
- 生产代码 `unwrap/expect` 不在此扫描，由 workspace clippy lint 强制。

## PV 加固轮（2026-12-23）
`redline-grep.sh` 规则不变；测试中故意改 `audit_log` 须标 `redline-ok`。发版与打包直接写在 `.github/workflows/release.yml`。
- `check-bundle-size.sh`：前端 JS gzip 合计 ≤900KB（CI 执行）。
- `gen_testdata.py`：生成 `docs/testdata/` 虚构数据（需 `cryptography`、`openpyxl`）。
