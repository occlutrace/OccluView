#!/usr/bin/env bash
# Regression tests for scripts/gen-third-party.sh.
# Usage: bash scripts/tests/test-gen-third-party.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d -t occluview-third-party-test-XXXXXX)"
trap 'rm -rf "$work"' EXIT

fixture="$work/repo"
mkdir -p "$fixture/scripts" "$work/bin"
cp "$repo_root/scripts/gen-third-party.sh" "$fixture/scripts/gen-third-party.sh"

# Stub cargo about. The notice carries CRLF, trailing whitespace, blank runs
# and unsorted sections so normalization has to fix every case.
cat > "$work/bin/cargo" <<'CARGO'
#!/usr/bin/env bash
set -euo pipefail
if [[ ${1:-} == "about" && ${2:-} == "--version" ]]; then
  echo "cargo-about 0.8.4"
  exit 0
fi
while [[ $# -gt 0 ]]; do
  if [[ $1 == "-o" ]]; then
    out="$2"
  fi
  shift
done
{
  printf '# Third-Party Notices\r\n'
  printf '\r\n'
  printf '\r\n'
  printf 'Stub notice.   \r\n'
  printf '\r\n'
  printf '## Licenses used\r\n'
  printf '\r\n'
  printf -- '- zlib License (1)\t\r\n'
  printf -- '- Apache License 2.0 (2)\r\n'
  printf '  \r\n'
  printf '## License texts\r\n'
  printf '\r\n'
  printf '### zlib License\r\n'
  printf '\r\n'
  printf 'Used by:\r\n'
  printf '\r\n'
  printf -- '- zcrate\r\n'
  printf -- '- acrate\r\n'
  printf '\r\n'
  printf 'zlib license text.  \r\n'
  printf '\r\n'
  printf '### Apache License 2.0\r\n'
  printf '\r\n'
  printf 'Used by:\r\n'
  printf '\r\n'
  printf -- '- ocrate\r\n'
  printf -- '- bcrate\r\n'
  printf '\r\n'
  printf 'SIL OPEN FONT LICENSE and UBUNTU FONT LICENCE sample.\r\n'
} > "$out"
CARGO
chmod +x "$work/bin/cargo"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

test_notice_normalization_preserves_mode() {
  notice="$fixture/THIRD-PARTY-NOTICES.md"
  printf 'placeholder\n' > "$notice"
  chmod 644 "$notice"
  (cd "$fixture" && PATH="$work/bin:$PATH" bash scripts/gen-third-party.sh) \
    > "$work/stdout" 2> "$work/stderr" || fail "gen-third-party.sh failed: $(cat "$work/stderr")"

  mode="$(stat -c %a "$notice")"
  [[ $mode == 644 ]] || fail "notice mode is $mode, expected 644"
  if grep -q $'\r' "$notice"; then
    fail "notice still contains a carriage return"
  fi
  if grep -Eq '[[:blank:]]$' "$notice"; then
    fail "notice still has trailing whitespace"
  fi
  python3 - "$notice" <<'PY' || fail "notice sections are not sorted"
import sys
from pathlib import Path

lines = Path(sys.argv[1]).read_text(encoding="utf-8").splitlines()
overview = lines[lines.index("## Licenses used") + 1:lines.index("## License texts")]
bullets = [line for line in overview if line]
assert bullets == sorted(bullets), bullets
headings = [line for line in lines if line.startswith("### ")]
assert headings == sorted(headings), headings
for heading in headings:
    start = lines.index(heading)
    used_by = lines.index("Used by:", start)
    crates = []
    for line in lines[used_by + 1:]:
        if not line:
            continue
        if not line.startswith("- "):
            break
        crates.append(line)
    assert crates == sorted(crates), (heading, crates)
PY
}

test_cargo_about_version_mismatch_is_rejected() {
  mkdir -p "$work/bin-mismatch"
  cat > "$work/bin-mismatch/cargo" <<'CARGO'
#!/usr/bin/env bash
if [[ ${1:-} == "about" && ${2:-} == "--version" ]]; then
  echo "cargo-about 0.8.5"
  exit 0
fi
exit 1
CARGO
  chmod +x "$work/bin-mismatch/cargo"

  set +e
  (cd "$fixture" && PATH="$work/bin-mismatch:$PATH" bash scripts/gen-third-party.sh) \
    > "$work/mismatch-stdout" 2> "$work/mismatch-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "a mismatched cargo-about version exited $status, expected 1"
  grep -q "cargo-about 0.8.4 is required" "$work/mismatch-stderr" \
    || fail "a mismatched cargo-about version did not name the required version"
}

test_notice_normalization_preserves_mode
test_cargo_about_version_mismatch_is_rejected
echo "gen-third-party tests passed."
