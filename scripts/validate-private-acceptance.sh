#!/usr/bin/env bash
# Optional maintainer acceptance against a private corpus described by a manifest.
# Usage:
#   OCCLUVIEW_PRIVATE_MANIFEST=/private/acceptance.json \
#   OCCLUVIEW_PRIVATE_CORPUS=/private/corpus \
#     scripts/validate-private-acceptance.sh
# Optional:
#   OCCLUVIEW_PRIVATE_PROFILE   debug (default) or release.
#   OCCLUVIEW_PRIVATE_FEATURES  optional; only search-probe is accepted.
#   OCCLUVIEW_RECEIPT           receipt path; defaults to
#                               dist/private-acceptance-<git-sha>-<run-stamp>.json.
#
# Manifest contract: crates/occluview-align/tests/private-acceptance.md.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$repo_root"

manifest_input="${OCCLUVIEW_PRIVATE_MANIFEST:-}"
corpus_input="${OCCLUVIEW_PRIVATE_CORPUS:-}"
if [[ -z "$manifest_input" || -z "$corpus_input" ]]; then
  echo "private acceptance requires OCCLUVIEW_PRIVATE_MANIFEST and OCCLUVIEW_PRIVATE_CORPUS" >&2
  exit 2
fi
if [[ ! -f "$manifest_input" ]]; then
  echo "private acceptance manifest is unavailable" >&2
  exit 2
fi
if [[ ! -d "$corpus_input" ]]; then
  echo "private acceptance corpus is unavailable" >&2
  exit 2
fi

manifest="$(realpath -e -- "$manifest_input" 2>/dev/null)" || {
  echo "private acceptance manifest is unavailable" >&2
  exit 2
}
corpus="$(realpath -e -- "$corpus_input" 2>/dev/null)" || {
  echo "private acceptance corpus is unavailable" >&2
  exit 2
}

target="crates/occluview-align/tests/private_acceptance.rs"
if [[ ! -f "$target" ]]; then
  echo "private acceptance test target is missing" >&2
  exit 2
fi

profile="${OCCLUVIEW_PRIVATE_PROFILE:-debug}"
case "$profile" in
  debug|release) ;;
  *)
    echo "OCCLUVIEW_PRIVATE_PROFILE must be debug or release" >&2
    exit 2
    ;;
esac

features="${OCCLUVIEW_PRIVATE_FEATURES:-}"
feature_args=()
if [[ -n "$features" ]]; then
  if [[ "$features" != "search-probe" ]]; then
    echo "private acceptance supports only the search-probe feature" >&2
    exit 2
  fi
  feature_args=(--features "$features")
fi

started_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
run_stamp="$(date -u +%Y%m%dT%H%M%SZ)"
revision="$(git rev-parse HEAD)"
receipt="${OCCLUVIEW_RECEIPT:-dist/private-acceptance-${revision}-${run_stamp}.json}"
if [[ -e "$receipt" ]]; then
  echo "private acceptance receipt path already exists; choose a new path" >&2
  exit 2
fi

scratch="$(mktemp -d -t occluview-private-acceptance-XXXXXX)"
result_path="$scratch/results.json"
log_path="$scratch/test.log"
receipt_tmp=""
cleanup() {
  [[ -z "$receipt_tmp" ]] || rm -f -- "$receipt_tmp"
  rm -rf -- "$scratch"
}
trap cleanup EXIT

# Prints "<clean|dirty> <sha256>" over the tracked diff and untracked file
# contents and symlink text; fails if an entry changes while being read.
tree_snapshot() {
  python3 - <<'PYTHON'
import hashlib
import os
import stat
import subprocess

diff = subprocess.run(
    ["git", "diff", "--binary", "HEAD"],
    check=True,
    stdout=subprocess.PIPE,
).stdout
status = subprocess.run(
    ["git", "status", "--porcelain=v1", "--untracked-files=all"],
    check=True,
    stdout=subprocess.PIPE,
).stdout
untracked = subprocess.run(
    ["git", "ls-files", "--others", "--exclude-standard", "-z"],
    check=True,
    stdout=subprocess.PIPE,
).stdout.split(b"\0")
digest = hashlib.sha256()
digest.update(b"occluview-worktree-diff-v2\0")
digest.update(len(diff).to_bytes(8, "big"))
digest.update(diff)

def identity(metadata):
    return (metadata.st_dev, metadata.st_ino, metadata.st_mode,
            metadata.st_size, metadata.st_mtime_ns, metadata.st_ctime_ns)

try:
    for raw_path in sorted(path for path in untracked if path):
        before = os.lstat(raw_path)
        digest.update(len(raw_path).to_bytes(8, "big"))
        digest.update(raw_path)
        if stat.S_ISLNK(before.st_mode):
            # Git retains the link text, not the contents of its destination.
            content = os.readlink(raw_path)
            digest.update(b"L")
            digest.update(len(content).to_bytes(8, "big"))
            digest.update(content)
        elif stat.S_ISREG(before.st_mode):
            flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
            with os.fdopen(os.open(raw_path, flags), "rb") as source:
                if identity(os.fstat(source.fileno())) != identity(before):
                    raise ValueError
                digest.update(b"F")
                digest.update(before.st_size.to_bytes(8, "big"))
                read_size = 0
                while chunk := source.read(1024 * 1024):
                    read_size += len(chunk)
                    if read_size > before.st_size:
                        raise ValueError
                    digest.update(chunk)
                if read_size != before.st_size or identity(os.fstat(source.fileno())) != identity(before):
                    raise ValueError
        else:
            raise ValueError
        if identity(os.lstat(raw_path)) != identity(before):
            raise ValueError
except (OSError, ValueError, OverflowError):
    raise SystemExit("source snapshot is unavailable or changed; no receipt was written") from None
print(("clean" if not status else "dirty") + " " + digest.hexdigest())
PYTHON
}

before_tree="$(tree_snapshot)"
before_revision="$(git rev-parse HEAD)"
if [[ "$before_revision" != "$revision" ]]; then
  echo "source revision changed during private acceptance setup; no receipt was written" >&2
  exit 1
fi
rustc_version="$(rustc --version --verbose 2>/dev/null)" || {
  echo "pinned rustc is unavailable" >&2
  exit 2
}
cargo_version="$(cargo --version 2>/dev/null)" || {
  echo "Cargo is unavailable" >&2
  exit 2
}

cargo_args=(test --locked --no-default-features -p occluview-align)
if [[ "$profile" == "release" ]]; then
  cargo_args+=(--release)
fi
cargo_args+=("${feature_args[@]}" --test private_acceptance private_acceptance_manifest -- --ignored --exact --nocapture --test-threads=1)

status=0
OCCLUVIEW_PRIVATE_MANIFEST="$manifest" \
OCCLUVIEW_PRIVATE_CORPUS="$corpus" \
OCCLUVIEW_PRIVATE_RESULT="$result_path" \
  cargo "${cargo_args[@]}" >"$log_path" 2>&1 || status=$?
if [[ $status -ne 0 ]]; then
  echo "private acceptance did not complete successfully; no receipt was written" >&2
  tail -n 40 "$log_path" >&2
  if [[ -s "$result_path" ]]; then
    python3 - "$result_path" <<'PYTHON' >&2
import json
import pathlib
import sys
try:
    result = json.loads(pathlib.Path(sys.argv[1]).read_bytes())
except (OSError, ValueError):
    raise SystemExit(0)
print("structured results for cases actually invoked:")
for case in result.get("cases", []):
    print(json.dumps({key: case.get(key) for key in (
        "case_id", "passed", "completion", "confidence", "reasons",
        "candidate_family", "candidate_proposal", "candidate_evidence",
        "rotation_error_deg", "translation_error_mm",
        "maximum_control_landmark_error_mm", "overlap_smaller",
        "rms_mm", "p95_mm", "examined_poses", "iterations", "elapsed_ms",
    )}, allow_nan=False))
PYTHON
  fi
  exit "$status"
fi
if [[ ! -s "$result_path" ]]; then
  echo "private acceptance target produced no structured results; no receipt was written" >&2
  exit 1
fi

finished_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
after_tree="$(tree_snapshot)"
after_revision="$(git rev-parse HEAD)"
if [[ "$before_tree" != "$after_tree" || "$revision" != "$after_revision" ]]; then
  echo "source tree changed during private acceptance; no receipt was written" >&2
  exit 1
fi

mkdir -p -- "$(dirname "$receipt")"
receipt_tmp="${receipt}.tmp.$$"
if [[ -e "$receipt_tmp" ]]; then
  echo "private acceptance temporary receipt path already exists" >&2
  exit 2
fi

PRIVATE_MANIFEST="$manifest" \
PRIVATE_CORPUS="$corpus" \
PRIVATE_RESULT="$result_path" \
PRIVATE_RECEIPT="$receipt_tmp" \
PRIVATE_STARTED="$started_at" \
PRIVATE_FINISHED="$finished_at" \
PRIVATE_REVISION="$revision" \
PRIVATE_TREE="$after_tree" \
PRIVATE_RUSTC="$rustc_version" \
PRIVATE_CARGO="$cargo_version" \
PRIVATE_PROFILE="$profile" \
PRIVATE_FEATURES="$features" \
python3 scripts/write-private-acceptance-receipt.py

python3 - "$receipt_tmp" "$receipt" <<'PYTHON'
import os
import sys
os.link(sys.argv[1], sys.argv[2])
os.unlink(sys.argv[1])
PYTHON
receipt_tmp=""
case_count="$(python3 - "$receipt" <<'PYTHON'
import json
import sys
print(len(json.load(open(sys.argv[1], encoding="utf-8"))["executed_case_ids"]))
PYTHON
)"
echo "private Align acceptance passed for $case_count manifest case(s)"
echo "path-free receipt written"
