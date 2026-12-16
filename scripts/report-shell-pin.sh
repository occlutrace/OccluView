#!/usr/bin/env bash
# Writes the shell pin report: the pinned revision, its tag, and the commits
# that touched the crates the shell links since that revision.
# Usage: scripts/report-shell-pin.sh [output.json]
# Without an argument it prints the report to stdout.
set -euo pipefail

cd "$(dirname "$0")/.."

pin_file="install/shell-pin.json"
if [[ ! -f "$pin_file" ]]; then
  echo "report-shell-pin: $pin_file is missing" >&2
  exit 1
fi

pin_fields_file="$(mktemp -t occluview-shell-pin-fields-XXXXXX)"
trap 'rm -f -- "$pin_fields_file"' EXIT
python3 -c '
import json
import re
import sys

pin_path = sys.argv[1]
try:
    with open(pin_path, encoding="utf-8") as source:
        pin = json.load(source)
except (OSError, ValueError):
    raise SystemExit(f"report-shell-pin: {pin_path} is not valid JSON") from None
if not isinstance(pin, dict):
    raise SystemExit(f"report-shell-pin: {pin_path} is not a JSON object")


def reject(key, problem):
    raise SystemExit(f"report-shell-pin: {pin_path} {problem} \"{key}\" field")


def text_field(key, required):
    if key not in pin:
        if required:
            reject(key, "is missing the")
        return ""
    value = pin[key]
    if not isinstance(value, str):
        reject(key, "has an invalid")
    return value


revision = text_field("revision", True)
if not re.fullmatch(r"[0-9a-f]{40}", revision):
    reject("revision", "has an invalid")
tag = text_field("tag", False)
if "shell_crates" not in pin:
    reject("shell_crates", "is missing the")
crates = pin["shell_crates"]
if not isinstance(crates, list) or any(
    not isinstance(crate, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", crate)
    for crate in crates
):
    reject("shell_crates", "has an invalid")
for key in ("why", "retire_when", "backport"):
    text_field(key, True)
print(revision, end="\0")
print(tag, end="\0")
for crate in crates:
    print(crate, end="\0")
' "$pin_file" > "$pin_fields_file"
mapfile -d '' -t pin_fields < "$pin_fields_file"

revision="${pin_fields[0]%$'\r'}"
tag="${pin_fields[1]%$'\r'}"

if ! git cat-file -e "${revision}^{commit}" 2>/dev/null; then
  echo "report-shell-pin: the pinned revision $revision is not in this clone." >&2
  echo "Fetch full history (git fetch --unshallow or fetch-depth: 0) before releasing." >&2
  exit 1
fi

paths=()
for crate in "${pin_fields[@]:2}"; do
  crate="${crate%$'\r'}"
  [[ -n "$crate" ]] && paths+=("crates/$crate")
done

if [[ ${#paths[@]} -eq 0 ]]; then
  echo "report-shell-pin: $pin_file lists no shell crates" >&2
  exit 1
fi

for crate in "${paths[@]}"; do
  if [[ ! -f "$crate/Cargo.toml" ]]; then
    echo "report-shell-pin: shell_crates names $crate, which is not a workspace member" >&2
    exit 1
  fi
done

# If the pin is not an ancestor of HEAD, measure from the HEAD commit with the
# same tree; without one, the pin itself is the base.
reachable=0
if git merge-base --is-ancestor "$revision" HEAD 2>/dev/null; then
  reachable=1
fi
pin_tree="$(git rev-parse "${revision}^{tree}" 2>/dev/null || true)"
delta_base="$revision"
if [[ -n "$pin_tree" ]] && [[ $reachable -eq 0 ]]; then
  # Do not exit early in awk; it SIGPIPEs git log and pipefail aborts the script.
  twin="$(git log --format='%H %T' HEAD 2>/dev/null \
    | awk -v tree="$pin_tree" '!found && $2 == tree { print $1; found = 1 }')"
  if [[ -n "$twin" ]]; then
    delta_base="$twin"
  fi
fi

# Commits that touched a crate the shell links.
delta_file="$(mktemp -t occluview-shell-delta-XXXXXX)"
trap 'rm -f -- "$pin_fields_file" "$delta_file"' EXIT
report_delta="$delta_file"
if command -v cygpath >/dev/null 2>&1; then
  report_delta="$(cygpath -w "$delta_file")"
fi
git log --no-merges --pretty=format:'%H %ad %s' --date=short \
  "${delta_base}..HEAD" -- "${paths[@]}" > "$delta_file" || true
commits="$(git rev-list --no-merges --count "${delta_base}..HEAD" -- "${paths[@]}" 2>/dev/null || echo 0)"

head_revision="$(git rev-parse HEAD)"
output="${1:-}"

REPORT_REVISION="$revision" \
REPORT_TAG="$tag" \
REPORT_HEAD="$head_revision" \
REPORT_COMMITS="$commits" \
REPORT_DELTA="$report_delta" \
REPORT_PIN_FILE="$pin_file" \
REPORT_DELTA_BASE="$delta_base" \
REPORT_REACHABLE="$reachable" \
python3 - "$output" <<'PYTHON'
"""Emit the shell-pin report as JSON."""

import json
import os
import pathlib
import subprocess
import sys

delta = pathlib.Path(os.environ["REPORT_DELTA"]).read_text(encoding="utf-8").splitlines()
pin = json.loads(pathlib.Path(os.environ["REPORT_PIN_FILE"]).read_text(encoding="utf-8"))
revision = os.environ["REPORT_REVISION"]
tag = os.environ["REPORT_TAG"]
delta_base = os.environ.get("REPORT_DELTA_BASE", revision)

reachable = os.environ["REPORT_REACHABLE"] == "1"

# A rewritten clone can make the pin look unreachable; the remote's tags are
# authoritative.
remote_tag = None
try:
    remote = subprocess.run(
        ["git", "ls-remote", "--tags", "origin"],
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
except (OSError, subprocess.SubprocessError, UnicodeDecodeError):
    remote = None
if remote is not None and remote.returncode == 0:
    wanted = {revision, delta_base}
    for line in remote.stdout.splitlines():
        fields = line.split()
        if len(fields) == 2 and fields[0] in wanted and fields[1].startswith("refs/tags/"):
            name = fields[1][len("refs/tags/") :]
            if name.endswith("^{}"):
                name = name[: -len("^{}")]
            remote_tag = name
            break

report = {
    "schema": 1,
    "kind": "occluview-shell-pin",
    "revision": revision,
    "tag": tag or None,
    "viewer_revision": os.environ["REPORT_HEAD"],
    "ancestor_of_viewer": reachable,
    "remote_tag": remote_tag,
    "shell_crates": pin["shell_crates"],
    "commits_behind": int(os.environ["REPORT_COMMITS"]),
    "commits": delta,
    # Commit the delta was measured from.
    "delta_base": delta_base,
    "why": pin["why"],
    "retire_when": pin["retire_when"],
    "backport": pin["backport"],
    "summary": (
        f"Explorer shell built from {revision[:12]}"
        + (f" ({tag})" if tag else "")
        + f"; {os.environ['REPORT_COMMITS']} commit(s) touching its crates since then"
        + (f" (measured from {delta_base[:12]})" if delta_base != revision else "")
    ),
}

text = json.dumps(report, indent=2) + "\n"
if sys.argv[1]:
    path = pathlib.Path(sys.argv[1])
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    print(report["summary"])
    print(f"report-shell-pin: {path}")
else:
    sys.stdout.write(text)
PYTHON
