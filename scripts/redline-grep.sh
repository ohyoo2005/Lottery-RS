#!/usr/bin/env bash
# 红线禁词扫描（设计文档 §18.2 / §22）。命中任意一条即失败。
# 用法：scripts/redline-grep.sh
set -uo pipefail
cd "$(dirname "$0")/.."

fail=0
check() { # $1=描述  $2=正则  其余=搜索路径
  local desc="$1" pat="$2"; shift 2
  local hits
  hits=$(grep -rnE --include='*.rs' --include='*.ts' --include='*.tsx' --include='*.js' \
    --exclude-dir=node_modules --exclude-dir=target --exclude-dir=dist --exclude-dir=gen \
    --exclude-dir=vendor "$pat" "$@" 2>/dev/null | grep -v 'redline-ok' || true)
  if [ -n "$hits" ]; then
    echo "✗ 红线命中：$desc"; echo "$hits"; fail=1
  fi
}

# T1 非密码学随机源
check "T1 Math.random()" 'Math\.random\(' ui/src
# T2 业务数据写浏览器存储（UI 偏好白键需用 // redline-ok 标注）
check "T2 localStorage/sessionStorage.setItem" '(localStorage|sessionStorage)\.setItem\(' ui/src
# T3 硬编码盐/密钥
check "T3 DEFAULT_SALT / 明文密码" 'DEFAULT_SALT|EnterpriseLottery2026' crates src-tauri ui/src
# 注：生产代码 unwrap/expect 由 workspace clippy lint（deny）强制，测试代码豁免，此处不重复扫描

# A1 审计只增：Rust 侧不得出现对 audit_log 的 UPDATE/DELETE
check "A1 audit_log UPDATE/DELETE" '(UPDATE|DELETE FROM)[[:space:]]+audit_log' crates src-tauri

if [ "$fail" -ne 0 ]; then
  echo; echo "红线扫描失败：请修复上述命中项（豁免须行内标注 redline-ok 并在评审中说明）。"; exit 1
fi
echo "✓ 红线扫描通过"
