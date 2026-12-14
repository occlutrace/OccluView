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

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

test_runtime_directory_is_private_and_removed() {
  env -u XDG_RUNTIME_DIR RECORD="$record" OCCLUVIEW_VK_ICD="$icd" \
    OCCLUVIEW_HEAVY_WRAPPER="$wrapper" bash scripts/test-linux.sh

  runtime_dir="$(sed -n 1p "$record")"
  mode="$(sed -n 2p "$record")"
  if [[ "$mode" != "0o700" ]]; then
    fail "XDG_RUNTIME_DIR mode is $mode, expected 0o700"
  fi
  if [[ -e "$runtime_dir" ]]; then
    fail "XDG_RUNTIME_DIR was not removed: $runtime_dir"
  fi
}

test_missing_configured_icd_is_reported() {
  if OCCLUVIEW_VK_ICD="$work/absent.json" bash scripts/test-linux.sh \
    > "$work/absent-stdout" 2> "$work/absent-stderr"; then
    fail "a missing configured ICD was accepted"
  else
    status=$?
  fi
  [[ $status -eq 2 ]] || fail "a missing configured ICD exited $status, expected 2"
  grep -q "OCCLUVIEW_VK_ICD is not a file: $work/absent.json" "$work/absent-stderr" \
    || fail "stderr does not name the configured ICD"
  if grep -q "/usr/share/vulkan/icd.d" "$work/absent-stderr"; then
    fail "stderr points at the default ICD directory for a configured path"
  fi
}

test_non_executable_wrapper_is_rejected() {
  local not_executable="$work/not-executable.sh"
  : > "$not_executable"
  if OCCLUVIEW_VK_ICD="$icd" OCCLUVIEW_HEAVY_WRAPPER="$not_executable" \
    bash scripts/test-linux.sh > "$work/wrapper-stdout" 2> "$work/wrapper-stderr"; then
    fail "a non-executable wrapper was accepted"
  else
    status=$?
  fi
  [[ $status -eq 2 ]] || fail "a non-executable wrapper exited $status, expected 2"
  grep -q "OCCLUVIEW_HEAVY_WRAPPER is not executable" "$work/wrapper-stderr" \
    || fail "stderr does not reject the non-executable wrapper"
}

test_runtime_directory_is_private_and_removed
test_missing_configured_icd_is_reported
test_non_executable_wrapper_is_rejected
echo "test-linux runtime directory tests passed."
