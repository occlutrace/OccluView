#!/usr/bin/env bash
# Regression test for scripts/test-linux.sh: the Vulkan runtime directory is
# private and removed when the script exits.
# Usage: bash scripts/tests/test-test-linux.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d -t occluview-test-linux-XXXXXX)"
trap 'rm -rf "$work"' EXIT

cd "$repo_root"

icd="$work/icd.json"
: > "$icd"

record="$work/record"
wrapper="$work/wrapper.sh"
cat > "$wrapper" <<'WRAPPER'
#!/bin/bash
{
  printf '%s\n' "$XDG_RUNTIME_DIR"
  python3 -c 'import os, sys; print(oct(os.stat(sys.argv[1]).st_mode & 0o777))' "$XDG_RUNTIME_DIR"
} > "$RECORD"
WRAPPER
chmod +x "$wrapper"

env -u XDG_RUNTIME_DIR RECORD="$record" OCCLUVIEW_VK_ICD="$icd" \
  OCCLUVIEW_HEAVY_WRAPPER="$wrapper" bash scripts/test-linux.sh

runtime_dir="$(sed -n 1p "$record")"
mode="$(sed -n 2p "$record")"
if [[ "$mode" != "0o700" ]]; then
  echo "FAIL: XDG_RUNTIME_DIR mode is $mode, expected 0o700" >&2
  exit 1
fi
if [[ -e "$runtime_dir" ]]; then
  echo "FAIL: XDG_RUNTIME_DIR was not removed: $runtime_dir" >&2
  exit 1
fi
echo "test-linux runtime directory tests passed."
