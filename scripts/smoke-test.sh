#!/usr/bin/env bash
# Smoke-test a packaged Sharpener app and MCP stdio bridge without a display.
# Keeps screenshot-demo-<suffix>.png and screenshot-home-<suffix>.png in <out-dir>.
set -euo pipefail

if [ "$#" -ne 4 ]; then
  echo "usage: $0 <sharpener-bin> <sharpener-mcp-bin> <out-dir> <suffix>" >&2
  exit 2
fi

app_bin=$1
mcp_bin=$2
out_dir=$3
suffix=$4

mkdir -p "$out_dir"
smoke_home="$out_dir/home-$suffix"
rm -rf "$smoke_home"
mkdir -p "$smoke_home"

if command -v cygpath >/dev/null 2>&1; then
  SHARPENER_HOME=$(cygpath -w "$smoke_home")
else
  SHARPENER_HOME="$smoke_home"
fi
export SHARPENER_HOME

demo_shot="$out_dir/screenshot-demo-$suffix.png"
home_shot="$out_dir/screenshot-home-$suffix.png"
export_png="$out_dir/export-$suffix.png"
export_svg="$out_dir/export-$suffix.svg"
export_pdf="$out_dir/export-$suffix.pdf"

cleanup() {
  rm -rf "$smoke_home" "$export_png" "$export_svg" "$export_pdf"
}
trap cleanup EXIT

app_help=$("$app_bin" --help)
grep -q "Sharpener" <<<"$app_help"

mcp_help=$("$mcp_bin" --help)
grep -q "sharpener-mcp" <<<"$mcp_help"

mcp_url=$("$mcp_bin" --url)
grep -q "http://127.0.0.1:" <<<"$mcp_url"

"$app_bin" --screenshot "$demo_shot" --demo --size 1280x800
test -s "$demo_shot"

"$app_bin" --screenshot "$home_shot" --home --size 1280x800
test -s "$home_shot"

"$app_bin" --export-png "$export_png" --demo
test -s "$export_png"

"$app_bin" --export-svg "$export_svg" --demo
test -s "$export_svg"
grep -q "<svg" "$export_svg"

"$app_bin" --export-pdf "$export_pdf" --demo
test -s "$export_pdf"
pdf_head=$(head -c 5 "$export_pdf")
test "$pdf_head" = "%PDF-"

mcp_out=$({
  printf '%s\n' \
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"smoke-test","version":"1.0.0"}}}' \
    '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
    '{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
  sleep 1
} | "$mcp_bin")
grep -q '"get_basic_info"' <<<"$mcp_out"
grep -q '"get_tokens"' <<<"$mcp_out"

echo "smoke tests passed for $suffix ($demo_shot, $home_shot)"
