#!/usr/bin/env bash
# Regression tests for scripts/report-shell-pin.sh.
# Usage: bash scripts/tests/test-report-shell-pin.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d -t occluview-shell-pin-test-XXXXXX)"
trap 'rm -rf "$work"' EXIT

origin="$work/origin.git"
fixture="$work/repo"
git init --quiet --bare "$origin"
git -C "$origin" symbolic-ref HEAD refs/heads/main
git init --quiet "$fixture"
git -C "$fixture" config user.email test@example.com
git -C "$fixture" config user.name test
mkdir -p "$fixture/crates/occluview-core" "$fixture/install" "$fixture/scripts"
printf '[package]\nname = "occluview-core"\nversion = "0.0.0"\n' > "$fixture/crates/occluview-core/Cargo.toml"
cp "$repo_root/scripts/report-shell-pin.sh" "$fixture/scripts/report-shell-pin.sh"
git -C "$fixture" add .
git -C "$fixture" commit --quiet -m "fixture"
git -C "$fixture" remote add origin "$origin"
git -C "$fixture" push --quiet origin HEAD:refs/heads/main
git -C "$fixture" tag v-light
git -C "$fixture" push --quiet origin v-light

revision="$(git -C "$fixture" rev-parse HEAD)"

write_pin() {
  cat > "$fixture/install/shell-pin.json" <<JSON
{
  "revision": "$revision",
  "tag": "",
  "shell_crates": $1,
  "why": "",
  "retire_when": "",
  "backport": ""
}
JSON
}

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

test_lightweight_tag_is_reported() {
  write_pin '["occluview-core"]'
  report="$(cd "$fixture" && bash scripts/report-shell-pin.sh)"
  python3 - "$report" <<'PY' || fail "remote_tag does not name the lightweight tag"
import json
import sys

report = json.loads(sys.argv[1])
assert report["remote_tag"] == "v-light", report["remote_tag"]
PY
}

test_empty_shell_crates_is_rejected() {
  write_pin '[]'
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "an empty shell_crates list was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q "lists no shell crates" "$work/stderr" || fail "stderr does not name the empty shell_crates list"
}

test_missing_pin_field_is_rejected() {
  cat > "$fixture/install/shell-pin.json" <<JSON
{
  "revision": "$revision",
  "tag": "",
  "shell_crates": ["occluview-core"],
  "retire_when": "",
  "backport": ""
}
JSON
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "a pin without why was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q 'is missing the "why" field' "$work/stderr" || fail "stderr does not name the missing why field"
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
}

test_lightweight_tag_is_reported
test_empty_shell_crates_is_rejected
test_missing_pin_field_is_rejected
echo "report-shell-pin tests passed."
