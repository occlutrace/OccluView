#!/usr/bin/env bash
# Tests for the argument checks in scripts/validate-private-acceptance.sh.
# Usage: bash scripts/tests/test-validate-private-acceptance.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d -t occluview-private-acceptance-test-XXXXXX)"
trap 'rm -rf "$work"' EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

manifest="$work/manifest.json"
corpus="$work/corpus"
mkdir -p "$corpus"
printf '{}\n' > "$manifest"

expect_rejected() {
  local expected="$1"
  shift
  if (cd "$repo_root" && env \
    -u OCCLUVIEW_PRIVATE_MANIFEST \
    -u OCCLUVIEW_PRIVATE_CORPUS \
    -u OCCLUVIEW_PRIVATE_PROFILE \
    -u OCCLUVIEW_PRIVATE_FEATURES \
    -u OCCLUVIEW_RECEIPT \
    "$@" bash scripts/validate-private-acceptance.sh) \
    > "$work/stdout" 2> "$work/stderr"; then
    fail "the invocation was accepted: $*"
  else
    status=$?
  fi
  [[ $status -eq 2 ]] || fail "exit status was $status, expected 2"
  actual="$(cat "$work/stderr")"
  [[ "$actual" == "$expected" ]] || fail "stderr was: $actual"
}

test_missing_environment_is_rejected() {
  local message="private acceptance requires OCCLUVIEW_PRIVATE_MANIFEST and OCCLUVIEW_PRIVATE_CORPUS"
  expect_rejected "$message"
  expect_rejected "$message" OCCLUVIEW_PRIVATE_MANIFEST="$manifest"
  expect_rejected "$message" OCCLUVIEW_PRIVATE_CORPUS="$corpus"
}

test_missing_manifest_is_rejected() {
  expect_rejected "private acceptance manifest is unavailable" \
    OCCLUVIEW_PRIVATE_MANIFEST="$work/absent.json" \
    OCCLUVIEW_PRIVATE_CORPUS="$corpus"
}

test_missing_corpus_is_rejected() {
  expect_rejected "private acceptance corpus is unavailable" \
    OCCLUVIEW_PRIVATE_MANIFEST="$manifest" \
    OCCLUVIEW_PRIVATE_CORPUS="$work/absent-corpus"
}

test_invalid_profile_is_rejected() {
  expect_rejected "OCCLUVIEW_PRIVATE_PROFILE must be debug or release" \
    OCCLUVIEW_PRIVATE_MANIFEST="$manifest" \
    OCCLUVIEW_PRIVATE_CORPUS="$corpus" \
    OCCLUVIEW_PRIVATE_PROFILE=fast
}

test_unsupported_features_are_rejected() {
  expect_rejected "private acceptance accepts no Cargo features" \
    OCCLUVIEW_PRIVATE_MANIFEST="$manifest" \
    OCCLUVIEW_PRIVATE_CORPUS="$corpus" \
    OCCLUVIEW_PRIVATE_FEATURES=search-probe
}

test_existing_receipt_path_is_rejected() {
  local receipt="$work/receipt.json"
  printf 'existing receipt\n' > "$receipt"
  cp "$receipt" "$work/receipt.expected"
  expect_rejected "private acceptance receipt path already exists; choose a new path" \
    OCCLUVIEW_PRIVATE_MANIFEST="$manifest" \
    OCCLUVIEW_PRIVATE_CORPUS="$corpus" \
    OCCLUVIEW_RECEIPT="$receipt"
  cmp -s "$receipt" "$work/receipt.expected" || fail "the existing receipt file was modified"
}

test_failure_diagnostic_ignores_malformed_result() {
  local root="$work/fake-root"
  local fake_bin="$work/fake-bin"
  local receipt="$work/never-written-receipt.json"
  mkdir -p "$root/scripts" \
    "$root/crates/occluview-align/tests/private_acceptance" \
    "$root/corpus" \
    "$fake_bin"
  cp "$repo_root/scripts/validate-private-acceptance.sh" \
    "$root/scripts/validate-private-acceptance.sh"
  cat > "$root/scripts/worktree-snapshot.py" <<'PYTHON'
print("clean " + "0" * 64)
PYTHON
  : > "$root/crates/occluview-align/tests/private_acceptance/main.rs"
  printf '{}\n' > "$root/manifest.json"

  cat > "$fake_bin/rustc" <<'SH'
#!/usr/bin/env bash
echo "rustc 1.98.0"
SH
  cat > "$fake_bin/git" <<'SH'
#!/usr/bin/env bash
echo "0000000000000000000000000000000000000000"
SH
  cat > "$fake_bin/cargo" <<'SH'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then
  echo "cargo 1.98.0"
  exit 0
fi
printf '[]\n' > "$OCCLUVIEW_PRIVATE_RESULT"
exit 7
SH
  chmod +x "$fake_bin/rustc" "$fake_bin/git" "$fake_bin/cargo"

  local status=0
  if (cd "$root" && env \
    -u OCCLUVIEW_PRIVATE_PROFILE \
    -u OCCLUVIEW_PRIVATE_FEATURES \
    PATH="$fake_bin:$PATH" \
    OCCLUVIEW_PRIVATE_MANIFEST="$root/manifest.json" \
    OCCLUVIEW_PRIVATE_CORPUS="$root/corpus" \
    OCCLUVIEW_RECEIPT="$receipt" \
    bash scripts/validate-private-acceptance.sh) \
    > "$work/stdout" 2> "$work/stderr"; then
    fail "the malformed result was accepted"
  else
    status=$?
  fi
  [[ $status -eq 7 ]] || fail "exit status was $status, expected 7"
  grep -Fq "private acceptance did not complete successfully; no receipt was written" \
    "$work/stderr" || fail "stderr was: $(cat "$work/stderr")"
  if grep -Fq "Traceback" "$work/stderr"; then
    fail "stderr contained a Python traceback: $(cat "$work/stderr")"
  fi
}

test_missing_environment_is_rejected
test_missing_manifest_is_rejected
test_missing_corpus_is_rejected
test_invalid_profile_is_rejected
test_unsupported_features_are_rejected
test_existing_receipt_path_is_rejected
test_failure_diagnostic_ignores_malformed_result
echo "validate-private-acceptance tests passed."
