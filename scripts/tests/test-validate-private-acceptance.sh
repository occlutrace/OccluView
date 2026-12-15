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
  if grep -q "Traceback" "$work/stderr"; then
    fail "stderr contains a Python traceback"
  fi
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
  expect_rejected "private acceptance supports only the search-probe feature" \
    OCCLUVIEW_PRIVATE_MANIFEST="$manifest" \
    OCCLUVIEW_PRIVATE_CORPUS="$corpus" \
    OCCLUVIEW_PRIVATE_FEATURES=vectorise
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

test_missing_environment_is_rejected
test_missing_manifest_is_rejected
test_missing_corpus_is_rejected
test_invalid_profile_is_rejected
test_unsupported_features_are_rejected
test_existing_receipt_path_is_rejected
echo "validate-private-acceptance tests passed."
