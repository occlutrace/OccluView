#!/usr/bin/env bash
# Tests for scripts/gen-third-party.sh.
# Usage: bash scripts/tests/test-gen-third-party.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d -t occluview-third-party-test-XXXXXX)"
trap 'rm -rf "$work"' EXIT

fixture="$work/repo"
mkdir -p "$fixture/scripts" "$fixture/docs/legal" "$work/bin"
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
  if [[ -n "${STUB_EXTRA_CRATE:-}" ]]; then
    printf -- '%s\r\n' "$STUB_EXTRA_CRATE"
  fi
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
  printf '%s\r\n' "${STUB_LICENCES:-SIL OPEN FONT LICENSE, UBUNTU FONT LICENCE and Copyright (c) 2014 John Slegers sample.}"
} > "$out"
CARGO
chmod +x "$work/bin/cargo"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

test_notice_normalization_preserves_mode() {
  notice="$fixture/docs/legal/THIRD-PARTY-NOTICES.md"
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

text = Path(sys.argv[1]).read_text(encoding="utf-8")
lines = text.splitlines()
assert text.endswith("\n") and not text.endswith("\n\n")
assert not any(first == second == "" for first, second in zip(lines, lines[1:]))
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

test_cargo_about_longer_version_is_rejected() {
  mkdir -p "$work/bin-longer"
  cat > "$work/bin-longer/cargo" <<'CARGO'
#!/usr/bin/env bash
if [[ ${1:-} == "about" && ${2:-} == "--version" ]]; then
  echo "cargo-about 0.8.40"
  exit 0
fi
exit 1
CARGO
  chmod +x "$work/bin-longer/cargo"

  set +e
  (cd "$fixture" && PATH="$work/bin-longer:$PATH" bash scripts/gen-third-party.sh) \
    > "$work/longer-stdout" 2> "$work/longer-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "cargo-about 0.8.40 exited $status, expected 1"
  grep -q "cargo-about 0.8.4 is required" "$work/longer-stderr" \
    || fail "cargo-about 0.8.40 did not report the required version"
}

test_missing_ofl_text_is_rejected() {
  set +e
  (cd "$fixture" && STUB_LICENCES="Apache License 2.0 sample." PATH="$work/bin:$PATH" \
    bash scripts/gen-third-party.sh) \
    > "$work/ofl-stdout" 2> "$work/ofl-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "a notice without OFL text exited $status, expected 1"
  grep -q "OFL font license text missing" "$work/ofl-stderr" \
    || fail "a notice without OFL text did not report the missing OFL license"
  if grep -q "Traceback" "$work/ofl-stderr"; then
    fail "a notice without OFL text raised a traceback"
  fi
}

test_missing_ubuntu_text_is_rejected() {
  set +e
  (cd "$fixture" && STUB_LICENCES="SIL OPEN FONT LICENSE sample." PATH="$work/bin:$PATH" \
    bash scripts/gen-third-party.sh) \
    > "$work/ubuntu-stdout" 2> "$work/ubuntu-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "a notice without Ubuntu text exited $status, expected 1"
  grep -q "Ubuntu font licence text missing" "$work/ubuntu-stderr" \
    || fail "a notice without Ubuntu text did not report the missing Ubuntu license"
  if grep -q "Traceback" "$work/ubuntu-stderr"; then
    fail "a notice without Ubuntu text raised a traceback"
  fi
}

test_missing_emoji_icon_font_text_is_rejected() {
  set +e
  (cd "$fixture" && STUB_LICENCES="SIL OPEN FONT LICENSE and UBUNTU FONT LICENCE sample." PATH="$work/bin:$PATH" \
    bash scripts/gen-third-party.sh) \
    > "$work/emoji-stdout" 2> "$work/emoji-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "a notice without emoji-icon-font text exited $status, expected 1"
  grep -q "emoji-icon-font license text missing" "$work/emoji-stderr" \
    || fail "a notice without emoji-icon-font text did not report the missing license"
  if grep -q "Traceback" "$work/emoji-stderr"; then
    fail "a notice without emoji-icon-font text raised a traceback"
  fi
}

test_first_party_crate_is_rejected() {
  set +e
  (cd "$fixture" && STUB_EXTRA_CRATE="- occluview-core" PATH="$work/bin:$PATH" \
    bash scripts/gen-third-party.sh) \
    > "$work/first-party-stdout" 2> "$work/first-party-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "a notice with a first-party crate exited $status, expected 1"
  grep -q "first-party crate leaked" "$work/first-party-stderr" \
    || fail "a notice with a first-party crate did not report the leak"
  if grep -q "Traceback" "$work/first-party-stderr"; then
    fail "a notice with a first-party crate raised a traceback"
  fi
}

test_notice_without_license_sections_is_rejected() {
  mkdir -p "$work/bin-minimal"
  cat > "$work/bin-minimal/cargo" <<'CARGO'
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
  printf '# Third-Party Notices\n'
  printf '\n'
  printf 'Stub notice.\n'
} > "$out"
CARGO
  chmod +x "$work/bin-minimal/cargo"

  set +e
  (cd "$fixture" && PATH="$work/bin-minimal:$PATH" bash scripts/gen-third-party.sh) \
    > "$work/minimal-stdout" 2> "$work/minimal-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "a notice without license sections exited $status, expected 1"
  grep -q "has no license sections" "$work/minimal-stderr" \
    || fail "a notice without license sections did not report the missing sections"
  if grep -q "Traceback" "$work/minimal-stderr"; then
    fail "a notice without license sections raised a traceback"
  fi
}

test_license_section_without_used_by_is_rejected() {
  mkdir -p "$work/bin-without-used-by"
  cat > "$work/bin-without-used-by/cargo" <<'CARGO'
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
  printf '# Third-Party Notices\n'
  printf '\n'
  printf '## Licenses used\n'
  printf '\n'
  printf -- '- zlib License (1)\n'
  printf '\n'
  printf '## License texts\n'
  printf '\n'
  printf '### zlib License\n'
  printf '\n'
  printf 'zlib license text.\n'
} > "$out"
CARGO
  chmod +x "$work/bin-without-used-by/cargo"

  set +e
  (cd "$fixture" && PATH="$work/bin-without-used-by:$PATH" bash scripts/gen-third-party.sh) \
    > "$work/without-used-by-stdout" 2> "$work/without-used-by-stderr"
  status=$?
  set -e

  [[ $status -eq 1 ]] || fail "a license section without Used by exited $status, expected 1"
  grep -q "docs/legal/THIRD-PARTY-NOTICES.md has a license section without a Used by list" \
    "$work/without-used-by-stderr" \
    || fail "a license section without Used by did not report the missing Used by list"
  if grep -q "Traceback" "$work/without-used-by-stderr"; then
    fail "a license section without Used by raised a traceback"
  fi
}

test_notice_normalization_preserves_mode
test_cargo_about_version_mismatch_is_rejected
test_cargo_about_longer_version_is_rejected
test_missing_ofl_text_is_rejected
test_missing_ubuntu_text_is_rejected
test_missing_emoji_icon_font_text_is_rejected
test_first_party_crate_is_rejected
test_notice_without_license_sections_is_rejected
test_license_section_without_used_by_is_rejected
echo "gen-third-party tests passed."
