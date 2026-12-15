#!/usr/bin/env bash
# Tests for scripts/report-shell-pin.sh.
# Usage: bash scripts/tests/test-report-shell-pin.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d -t occluview-shell-pin-test-XXXXXX)"
trap 'rm -rf "$work"' EXIT

build_fixture() {
  local root="$1"
  origin="$root/origin.git"
  fixture="$root/repo"
  git init --quiet --bare "$origin"
  git -C "$origin" symbolic-ref HEAD refs/heads/main
  git init --quiet "$fixture"
  git -C "$fixture" config user.email test@example.com
  git -C "$fixture" config user.name test
  mkdir -p "$fixture/crates/occluview-core" "$fixture/install" "$fixture/scripts"
  printf '[package]\nname = "occluview-core"\nversion = "0.0.0"\n' > "$fixture/crates/occluview-core/Cargo.toml"
  printf '[workspace]\nmembers = ["crates/occluview-core"]\n' > "$fixture/Cargo.toml"
  cp "$repo_root/scripts/report-shell-pin.sh" "$fixture/scripts/report-shell-pin.sh"
  git -C "$fixture" add .
  git -C "$fixture" commit --quiet -m "fixture"
  git -C "$fixture" remote add origin "$origin"
  git -C "$fixture" push --quiet origin HEAD:refs/heads/main
}

build_fixture "$work/main"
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

test_report_writes_output_file() {
  write_pin '["occluview-core"]'
  out="$work/out/report.json"
  (cd "$fixture" && bash scripts/report-shell-pin.sh "$out") > "$work/stdout"
  [[ -f "$out" ]] || fail "the report file was not written"
  python3 - "$out" "$work/stdout" "$revision" <<'PY' || fail "the report file or its stdout lines are wrong"
import json
import sys

path, stdout_path, revision = sys.argv[1:4]
report = json.loads(open(path, encoding="utf-8").read())
assert report["revision"] == revision, report["revision"]
lines = open(stdout_path, encoding="utf-8").read().splitlines()
assert lines == [report["summary"], f"report-shell-pin: {path}"], lines
PY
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

test_path_like_shell_crate_is_rejected() {
  write_pin '[".."]'
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "a path-like shell crate was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q 'has an invalid "shell_crates" field' "$work/stderr" || fail "stderr does not reject the path-like shell crate"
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

test_malformed_pin_json_is_rejected() {
  printf '{"revision":' > "$fixture/install/shell-pin.json"
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "malformed pin JSON was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q "is not valid JSON" "$work/stderr" || fail "stderr does not report the invalid pin JSON"
  grep -q "report-shell-pin:" "$work/stderr" || fail "stderr does not prefix the pin error with report-shell-pin"
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
}

test_non_object_pin_is_rejected() {
  printf 'null\n' > "$fixture/install/shell-pin.json"
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "a non-object pin was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q "is not a JSON object" "$work/stderr" || fail "stderr does not reject the non-object pin"
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
}

test_rewritten_clone_measures_from_matching_tree() {
  build_fixture "$work/rewritten"
  local pin_revision rewritten
  pin_revision="$(git -C "$fixture" rev-parse HEAD)"
  git -C "$fixture" commit --quiet --amend -m rewritten
  rewritten="$(git -C "$fixture" rev-parse HEAD)"
  revision="$pin_revision"
  write_pin '["occluview-core"]'
  report="$(cd "$fixture" && bash scripts/report-shell-pin.sh)"
  python3 - "$report" "$rewritten" <<'PY' || fail "the rewritten clone was not measured from the matching tree"
import json
import sys

report = json.loads(sys.argv[1])
assert report["ancestor_of_viewer"] is False, report["ancestor_of_viewer"]
assert report["delta_base"] == sys.argv[2], (report["delta_base"], sys.argv[2])
assert report["commits_behind"] == 0, report["commits_behind"]
PY
}

test_annotated_tag_is_reported() {
  build_fixture "$work/annotated"
  git -C "$fixture" tag -a v-annotated -m annotated
  git -C "$fixture" push --quiet origin v-annotated
  revision="$(git -C "$fixture" rev-parse HEAD)"
  write_pin '["occluview-core"]'
  report="$(cd "$fixture" && bash scripts/report-shell-pin.sh)"
  python3 - "$report" <<'PY' || fail "remote_tag does not name the annotated tag"
import json
import sys

report = json.loads(sys.argv[1])
assert report["remote_tag"] == "v-annotated", report["remote_tag"]
PY
}

test_crate_commit_is_counted_in_delta() {
  build_fixture "$work/delta"
  local base
  base="$(git -C "$fixture" rev-parse HEAD)"
  printf 'note\n' > "$fixture/crates/occluview-core/note.txt"
  git -C "$fixture" add crates/occluview-core/note.txt
  git -C "$fixture" commit --quiet -m "touch shell crate"
  printf 'readme\n' > "$fixture/README.md"
  git -C "$fixture" add README.md
  git -C "$fixture" commit --quiet -m "touch other file"
  revision="$base"
  write_pin '["occluview-core"]'
  report="$(cd "$fixture" && bash scripts/report-shell-pin.sh)"
  python3 - "$report" <<'PY' || fail "the crate commit was not counted in the delta"
import json
import sys

report = json.loads(sys.argv[1])
assert report["commits_behind"] == 1, report["commits_behind"]
assert len(report["commits"]) == 1, report["commits"]
assert report["commits"][0].endswith(" touch shell crate"), report["commits"]
PY
}

test_missing_pinned_revision_is_rejected() {
  revision="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  write_pin '["occluview-core"]'
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "a missing pinned revision was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q "is not in this clone" "$work/stderr" || fail "stderr does not report the missing pinned revision"
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
}

test_revision_that_is_not_a_commit_sha_is_rejected() {
  revision="HEAD"
  write_pin '["occluview-core"]'
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "a revision that is not a commit SHA was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q 'has an invalid "revision" field' "$work/stderr" || fail "stderr does not reject the non-SHA revision"
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
}

test_missing_pin_file_is_rejected() {
  build_fixture "$work/missing-pin"
  rm -f "$fixture/install/shell-pin.json"
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "a missing pin file was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q "report-shell-pin: install/shell-pin.json is missing" "$work/stderr" \
    || fail "stderr does not report the missing pin file"
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
}

test_shell_crate_without_manifest_is_rejected() {
  build_fixture "$work/absent-crate"
  revision="$(git -C "$fixture" rev-parse HEAD)"
  write_pin '["absent"]'
  if (cd "$fixture" && bash scripts/report-shell-pin.sh) > "$work/stdout" 2> "$work/stderr"; then
    fail "a shell crate without a manifest was accepted"
  else
    status=$?
  fi
  [[ $status -eq 1 ]] || fail "exit status was $status, expected 1"
  grep -q "report-shell-pin: shell_crates names crates/absent, which is not a workspace member" \
    "$work/stderr" \
    || fail "stderr does not report the absent workspace member"
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
}

test_report_writes_output_file
test_lightweight_tag_is_reported
test_empty_shell_crates_is_rejected
test_path_like_shell_crate_is_rejected
test_missing_pin_field_is_rejected
test_malformed_pin_json_is_rejected
test_non_object_pin_is_rejected
test_rewritten_clone_measures_from_matching_tree
test_annotated_tag_is_reported
test_crate_commit_is_counted_in_delta
test_missing_pinned_revision_is_rejected
test_revision_that_is_not_a_commit_sha_is_rejected
test_missing_pin_file_is_rejected
test_shell_crate_without_manifest_is_rejected
echo "report-shell-pin tests passed."
