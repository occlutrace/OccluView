#!/usr/bin/env bash
# Regression test for CARGO_TARGET_DIR handling in install/linux/build-deb.sh.
# Usage: bash scripts/tests/test-build-deb-cargo-target-dir.sh
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/install/linux" "$tmp/cargo-target/release-unwind"
cp "$repo_root/install/linux/build-deb.sh" "$tmp/install/linux/build-deb.sh"
cat > "$tmp/Cargo.toml" <<'TOML'
[workspace.package]
version = "1.2.3"
TOML
for binary in occluview occluview-cli; do
  path="$tmp/cargo-target/release-unwind/$binary"
  printf '#!/bin/sh\nexit 0\n' > "$path"
  chmod 0755 "$path"
done

status=0
stderr="$(
  CARGO_TARGET_DIR="$tmp/cargo-target" \
    bash "$tmp/install/linux/build-deb.sh" --no-build 2>&1 >/dev/null
)" || status=$?

if [[ "$status" -eq 0 ]]; then
  echo "FAIL: --no-build accepted a package without provenance" >&2
  exit 1
fi
if [[ "$stderr" != *".occluview-build-provenance"* ]]; then
  echo "FAIL: error does not name the provenance file: $stderr" >&2
  exit 1
fi
if [[ "$stderr" == *"requires both release binaries"* ]]; then
  echo "FAIL: script ignored CARGO_TARGET_DIR: $stderr" >&2
  exit 1
fi

echo "build-deb cargo target dir tests passed."
