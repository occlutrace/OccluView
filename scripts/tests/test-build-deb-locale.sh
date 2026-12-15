#!/usr/bin/env bash
# Regression test for locale-independent changelog dates in install/linux/build-deb.sh.
# Run after one normal install/linux/build-deb.sh so the release binaries and
# their provenance exist.
# Usage: bash scripts/tests/test-build-deb-locale.sh
# Exit 77 means the release binaries are absent; a runner must treat it as skipped, not passed.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$repo_root"

release_profile_dir="release-unwind"
provenance_file="target/$release_profile_dir/.occluview-build-provenance"
if [[ ! -x "target/$release_profile_dir/occluview" ||
  ! -x "target/$release_profile_dir/occluview-cli" ||
  ! -r "$provenance_file" ]]; then
  echo "SKIP: run install/linux/build-deb.sh once before this test" >&2
  exit 77
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/bin" "$tmp/root"
cat > "$tmp/bin/date" <<'WRAPPER'
#!/bin/sh
if [ "${LC_ALL:-}" != C ] && [ "${LC_ALL:-}" != POSIX ] &&
  [ "${LC_TIME:-}" != C ] && [ "${LC_TIME:-}" != POSIX ]; then
  echo "jeu., 01 janv. 2026 00:00:00 +0000"
else
  exec /usr/bin/date "$@"
fi
WRAPPER
chmod 0755 "$tmp/bin/date"

package="$(
  PATH="$tmp/bin:$PATH" SOURCE_DATE_EPOCH=1767225600 LC_ALL=fr_FR.UTF-8 \
    install/linux/build-deb.sh --no-build | tail -n 1
)"

dpkg-deb -x "$package" "$tmp/root"
gzip -dc "$tmp/root/usr/share/doc/occluview/changelog.gz" > "$tmp/changelog"
trailer="$(tail -n 1 "$tmp/changelog")"

if printf '%s\n' "$trailer" | LC_ALL=C grep -q '[^ -~]'; then
  echo "FAIL: changelog trailer contains non-ASCII bytes: $trailer" >&2
  exit 1
fi
if ! printf '%s\n' "$trailer" | LC_ALL=C grep -Eq \
  '^ -- .* (Mon|Tue|Wed|Thu|Fri|Sat|Sun), [0-9]{2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) [0-9]{4} [0-9]{2}:[0-9]{2}:[0-9]{2} \+0000$'; then
  echo "FAIL: changelog trailer is not an English RFC 2822 date: $trailer" >&2
  exit 1
fi

echo "build-deb locale tests passed."
