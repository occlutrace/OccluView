#!/usr/bin/env bash
# Regenerates docs/legal/THIRD-PARTY-NOTICES.md from Cargo.lock using cargo-about 0.8.4.
# Run after any dependency change.
set -euo pipefail
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"
mkdir -p docs/legal

cargo_about_version="$(cargo about --version 2>/dev/null || true)"
if [[ "$cargo_about_version" != "cargo-about 0.8.4" ]]; then
  echo "cargo-about 0.8.4 is required to regenerate docs/legal/THIRD-PARTY-NOTICES.md; found: ${cargo_about_version:-none}" >&2
  exit 1
fi

cargo about generate --workspace --all-features --locked --fail \
  about.hbs -o docs/legal/THIRD-PARTY-NOTICES.md

# Normalize whitespace in place so the output is stable. Rewriting the existing
# file keeps its mode; mktemp plus mv would replace it with 0600.
python3 - <<'PY'
from pathlib import Path

notice_path = Path("docs/legal/THIRD-PARTY-NOTICES.md")
text = notice_path.read_text(encoding="utf-8").replace("\r\n", "\n").replace("\r", "\n")
normalized = []
pending_blank = False
for line in (line.rstrip(" \t\v\f\r") for line in text.split("\n")):
    if line:
        if pending_blank and normalized:
            normalized.append("")
        normalized.append(line)
        pending_blank = False
    else:
        pending_blank = True
body = "\n".join(normalized)
notice_path.write_text(body + "\n" if body else "", encoding="utf-8", newline="\n")
PY

# cargo-about emits license groups in hash order; sort them for stability.
python3 - <<'PY'
from pathlib import Path

notice_path = Path("docs/legal/THIRD-PARTY-NOTICES.md")
lines = notice_path.read_text(encoding="utf-8").splitlines()

if "## Licenses used" not in lines or "## License texts" not in lines:
    raise SystemExit("gen-third-party: docs/legal/THIRD-PARTY-NOTICES.md has no license sections")
overview_heading = lines.index("## Licenses used")
overview_start = overview_heading + 1
while overview_start < len(lines) and not lines[overview_start]:
    overview_start += 1
overview_end = overview_start
while overview_end < len(lines) and lines[overview_end].startswith("- "):
    overview_end += 1
lines[overview_start:overview_end] = sorted(lines[overview_start:overview_end])

license_heading = lines.index("## License texts")
section_starts = []
inside_fence = False
for index in range(license_heading + 1, len(lines)):
    if lines[index] == "```":
        inside_fence = not inside_fence
    elif not inside_fence and lines[index].startswith("### "):
        section_starts.append(index)

if not section_starts:
    raise SystemExit("gen-third-party: docs/legal/THIRD-PARTY-NOTICES.md has no license sections")
prefix = lines[:section_starts[0]]
sections = []
for position, start in enumerate(section_starts):
    end = section_starts[position + 1] if position + 1 < len(section_starts) else len(lines)
    section = lines[start:end]

    if "Used by:" not in section:
        raise SystemExit(
            "gen-third-party: docs/legal/THIRD-PARTY-NOTICES.md has a license section without a Used by list"
        )
    used_by = section.index("Used by:")
    crate_start = used_by + 1
    while crate_start < len(section) and not section[crate_start]:
        crate_start += 1
    crate_end = crate_start
    while crate_end < len(section) and section[crate_end].startswith("- "):
        crate_end += 1
    section[crate_start:crate_end] = sorted(section[crate_start:crate_end])
    sections.append("\n".join(section).strip())

canonical = "\n\n".join(["\n".join(prefix).rstrip(), *sorted(sections)]) + "\n"
notice_path.write_text(canonical, encoding="utf-8", newline="\n")
PY

# Font licenses must be present and no first-party crate may appear in the notice.
grep -q "SIL OPEN FONT LICENSE" docs/legal/THIRD-PARTY-NOTICES.md || {
  echo "OFL font license text missing from docs/legal/THIRD-PARTY-NOTICES.md" >&2
  exit 1
}
grep -q "UBUNTU FONT LICENCE" docs/legal/THIRD-PARTY-NOTICES.md || {
  echo "Ubuntu font licence text missing from docs/legal/THIRD-PARTY-NOTICES.md" >&2
  exit 1
}
grep -q "Copyright (c) 2014 John Slegers" docs/legal/THIRD-PARTY-NOTICES.md || {
  echo "emoji-icon-font license text missing from docs/legal/THIRD-PARTY-NOTICES.md" >&2
  exit 1
}
if grep -q "^- occluview" docs/legal/THIRD-PARTY-NOTICES.md; then
  echo "first-party crate leaked into docs/legal/THIRD-PARTY-NOTICES.md" >&2
  exit 1
fi
