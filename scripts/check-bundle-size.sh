#!/usr/bin/env bash
# 前端体积预算（设计文档 §6.3）：全部 JS 分包 gzip 合计 ≤ 900KB。需先 `npm run build`。
set -euo pipefail
dir="$(cd "$(dirname "$0")/.." && pwd)/ui/dist/assets"
limit=$((900 * 1024))
total=0
for f in "$dir"/*.js; do
  total=$((total + $(gzip -9c "$f" | wc -c)))
done
echo "前端 JS gzip 合计：$((total / 1024))KB（预算 $((limit / 1024))KB）"
if [ "$total" -gt "$limit" ]; then
  echo "超出体积预算：请检查新增依赖或按页面分包后重试。" >&2
  exit 1
fi
