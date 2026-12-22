#!/usr/bin/env bash
# Tests for scripts/release handoff and --resume.
# Usage: bash scripts/tests/test-release-handoff.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d -t occluview-release-handoff-test-XXXXXX)"
trap 'rm -rf "$work"' EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

new_fixture() {
  local root="$1"
  origin="$root/origin.git"
  fixture="$root/repo"
  git init --quiet --bare "$origin"
  git init --quiet "$fixture"
  git -C "$fixture" config user.name test
  git -C "$fixture" config user.email test@example.com
  git -C "$fixture" config commit.gpgsign false
  git -C "$fixture" config tag.gpgsign false
  mkdir -p "$fixture/scripts"
  cp "$repo_root/scripts/release" "$fixture/scripts/release"
  printf '[workspace.package]\nversion = "1.2.3"\n' > "$fixture/Cargo.toml"
  printf 'readme\n' > "$fixture/README.md"
  cat > "$fixture/scripts/publish-release.py" <<'PYTHON'
import json
import os
import sys

with open(os.environ["PUBLISH_LOG"], "a", encoding="utf-8") as log:
    log.write(json.dumps(sys.argv[1:]) + "\n")
PYTHON
  git -C "$fixture" add .
  git -C "$fixture" commit --quiet -m "fixture"
  git -C "$fixture" remote add origin "$origin"
  git -C "$fixture" push --quiet origin HEAD:refs/heads/main
}

mkdir -p "$work/bin"
cat > "$work/bin/gh" <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$GH_LOG"
case "$1 $2" in
  "run list") echo "${VERIFIED_RUNS:-1}" ;;
esac
SH
chmod 0755 "$work/bin/gh"
cat > "$work/bin/cargo" <<'SH'
#!/bin/sh
exit 0
SH
chmod 0755 "$work/bin/cargo"
mkdir -p "$work/fail-bin"
cat > "$work/fail-bin/cargo" <<'SH'
#!/bin/sh
exit 1
SH
chmod 0755 "$work/fail-bin/cargo"

gh_log="$work/gh.log"
publish_log="$work/publish.log"
: > "$gh_log"
: > "$publish_log"

run_release() {
  local root="$1"
  shift
  (cd "$root" && env \
    GIT_CONFIG_GLOBAL=/dev/null \
    GIT_CONFIG_SYSTEM=/dev/null \
    GH_LOG="$gh_log" \
    PUBLISH_LOG="$publish_log" \
    PATH="${RELEASE_PATH:-$work/bin}:$PATH" \
    bash scripts/release "$@")
}

new_fixture "$work/main"

test_invalid_usage_is_rejected() {
  local status=0
  run_release "$fixture" > "$work/stdout" 2> "$work/stderr" || status=$?
  [[ $status -eq 2 ]] || fail "invalid usage exited $status, expected 2"
  grep -q "Usage: scripts/release handoff \[--resume\]" "$work/stderr" \
    || fail "invalid usage did not print the usage line"

  status=0
  run_release "$fixture" handoff --resume extra > "$work/stdout" 2> "$work/stderr" || status=$?
  [[ $status -eq 2 ]] || fail "extra arguments exited $status, expected 2"
}

test_dirty_worktree_is_rejected() {
  local status=0
  printf 'dirty\n' >> "$fixture/README.md"
  run_release "$fixture" handoff > "$work/stdout" 2> "$work/stderr" || status=$?
  git -C "$fixture" restore README.md
  [[ $status -eq 1 ]] || fail "a dirty worktree exited $status, expected 1"
  grep -q "Commit the release source before handing it off." "$work/stderr" \
    || fail "a dirty worktree did not report the uncommitted source"
  if git -C "$fixture" rev-parse --verify refs/tags/v1.2.3 >/dev/null 2>&1; then
    fail "a dirty worktree still created the release tag"
  fi
}

test_handoff_tags_and_pushes_source() {
  local source status=0
  source="$(git -C "$fixture" rev-parse HEAD)"
  : > "$gh_log"
  run_release "$fixture" handoff > "$work/stdout" 2> "$work/stderr" || status=$?
  [[ $status -eq 0 ]] || fail "handoff exited $status: $(cat "$work/stderr")"
  grep -q "Handed off v1.2.3 ($source)" "$work/stdout" \
    || fail "handoff stdout did not name the tag and source"
  grep -q "actions/workflows/package.yml" "$work/stdout" \
    || fail "handoff stdout did not name the Package workflow"
  local tag_sha remote_sha
  tag_sha="$(git -C "$fixture" rev-parse 'refs/tags/v1.2.3^{commit}')"
  [[ "$tag_sha" == "$source" ]] || fail "release tag points at $tag_sha, expected $source"
  remote_sha="$(git --git-dir "$origin" rev-parse 'refs/tags/v1.2.3^{commit}')"
  [[ "$remote_sha" == "$source" ]] || fail "remote tag points at $remote_sha, expected $source"
  grep -F "workflow enable package.yml --repo occlutrace/OccluView" "$gh_log" >/dev/null \
    || fail "handoff did not enable the Package workflow"
}

test_existing_remote_tag_is_rejected() {
  local status=0 before after
  before="$(git --git-dir "$origin" rev-parse 'refs/tags/v1.2.3^{commit}')"
  run_release "$fixture" handoff > "$work/stdout" 2> "$work/stderr" || status=$?
  [[ $status -eq 1 ]] || fail "an existing release tag exited $status, expected 1"
  grep -q "already exists; existing releases are never overwritten" "$work/stderr" \
    || fail "an existing release tag did not report the refusal"
  after="$(git --git-dir "$origin" rev-parse 'refs/tags/v1.2.3^{commit}')"
  [[ "$after" == "$before" ]] || fail "an existing release tag was moved"
}

test_resume_uses_the_tagged_source() {
  local tag_sha head_sha status=0
  tag_sha="$(git -C "$fixture" rev-parse 'refs/tags/v1.2.3^{commit}')"
  printf 'next\n' > "$fixture/NEXT.md"
  git -C "$fixture" add NEXT.md
  git -C "$fixture" commit --quiet -m "next"
  head_sha="$(git -C "$fixture" rev-parse HEAD)"
  [[ "$head_sha" != "$tag_sha" ]] || fail "fixture did not advance HEAD"
  : > "$publish_log"
  run_release "$fixture" handoff --resume > "$work/stdout" 2> "$work/stderr" || status=$?
  [[ $status -eq 0 ]] || fail "resume exited $status: $(cat "$work/stderr")"
  python3 - "$publish_log" "$tag_sha" <<'PY' || fail "resume passed the wrong tag source"
import json
import sys

path, expected = sys.argv[1:3]
lines = open(path, encoding="utf-8").read().splitlines()
assert len(lines) == 1, lines
args = json.loads(lines[0])
assert args == [
    "--repo",
    "occlutrace/OccluView",
    "--tag",
    "v1.2.3",
    "--source-sha",
    expected,
], args
PY
}

test_failing_release_check_prevents_tagging() {
  new_fixture "$work/failing"
  local status=0
  RELEASE_PATH="$work/fail-bin" \
    run_release "$fixture" handoff > "$work/stdout" 2> "$work/stderr" || status=$?
  [[ $status -ne 0 ]] || fail "a failing release check still handed off"
  if git -C "$fixture" rev-parse --verify refs/tags/v1.2.3 >/dev/null 2>&1; then
    fail "a failing release check still created the release tag"
  fi
  if git --git-dir "$origin" rev-parse --verify refs/tags/v1.2.3 >/dev/null 2>&1; then
    fail "a failing release check still pushed the release tag"
  fi
}

test_unverified_commit_is_not_tagged() {
  new_fixture "$work/unverified"
  local status=0
  VERIFIED_RUNS=0 run_release "$fixture" handoff > "$work/stdout" 2> "$work/stderr" || status=$?
  [[ $status -ne 0 ]] || fail "a commit without a verified build was handed off"
  if git --git-dir "$origin" rev-parse --verify refs/tags/v1.2.3 >/dev/null 2>&1; then
    fail "a commit without a verified build was tagged"
  fi
  grep -q -- "--commit $(git -C "$fixture" rev-parse HEAD)" "$gh_log" \
    || fail "the verification of this commit was not asked for"
}

test_invalid_usage_is_rejected
test_dirty_worktree_is_rejected
test_handoff_tags_and_pushes_source
test_existing_remote_tag_is_rejected
test_resume_uses_the_tagged_source
test_failing_release_check_prevents_tagging
test_unverified_commit_is_not_tagged
echo "release handoff tests passed."
