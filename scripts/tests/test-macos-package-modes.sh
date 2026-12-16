#!/usr/bin/env bash
# Test for caller-independent app bundle, disk image and package modes in
# install/macos/build-app.sh, install/macos/build-dmg.sh and
# install/macos/build-pkg.sh.
# Run on a native Apple Silicon Mac after one release build so the binaries exist.
# Usage: bash scripts/tests/test-macos-package-modes.sh
# Exit 77 means the test environment is unavailable; a runner must treat it as skipped, not passed.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$repo_root"
cargo_target_dir="${CARGO_TARGET_DIR:-target}"

if [[ "$(uname -s)" != Darwin || "$(uname -m)" != arm64 ]]; then
  echo "SKIP: requires a native Apple Silicon Mac" >&2
  exit 77
fi

if [[ ! -x "$cargo_target_dir/aarch64-apple-darwin/release-unwind/occluview" ||
  ! -x "$cargo_target_dir/aarch64-apple-darwin/release-unwind/occluview-cli" ]]; then
  echo "SKIP: run the Apple Silicon release build once before this test" >&2
  exit 77
fi

bundle="$cargo_target_dir/macos/OccluView.app"
(umask 077; bash install/macos/build-app.sh --no-build >/dev/null)
(umask 077; bash install/macos/build-pkg.sh --no-build >/dev/null)

for path in \
  "$bundle/Contents/Info.plist" \
  "$bundle/Contents/Resources/README.txt" \
  "$bundle/Contents/Resources/Legal/LICENSE" \
  "$bundle/Contents/Resources/occluview.icns"; do
  mode="$(stat -f '%Lp' "$path")"
  if [[ "$mode" != 644 ]]; then
    echo "FAIL: $path is mode $mode, expected 644" >&2
    exit 1
  fi
done

version="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$bundle/Contents/Info.plist")"
package="$cargo_target_dir/macos/OccluView-${version}-aarch64.pkg"
if [[ ! -f "$package" ]]; then
  echo "FAIL: build-pkg.sh did not create $package" >&2
  exit 1
fi

expanded="$(mktemp -d "${TMPDIR:-/tmp}/occluview-pkg-expand.XXXXXX")"
trap 'rm -rf "$expanded"' EXIT
pkgutil --expand-full "$package" "$expanded/expanded"
applications_dir="$(find "$expanded/expanded" -type d -name Applications -print -quit)"
if [[ -z "$applications_dir" ]]; then
  echo "FAIL: expanded package has no Applications directory" >&2
  exit 1
fi
mode="$(stat -f '%Lp' "$applications_dir")"
if [[ "$mode" != 755 ]]; then
  echo "FAIL: package Applications directory is mode $mode, expected 755" >&2
  exit 1
fi

(umask 077; bash install/macos/build-dmg.sh --no-build >/dev/null)
disk_image="$cargo_target_dir/macos/OccluView-${version}-aarch64.dmg"
if [[ ! -f "$disk_image" ]]; then
  echo "FAIL: build-dmg.sh did not create $disk_image" >&2
  exit 1
fi
mode="$(stat -f '%Lp' "$disk_image")"
if [[ "$mode" != 644 ]]; then
  echo "FAIL: $disk_image is mode $mode, expected 644" >&2
  exit 1
fi

echo "macOS package mode tests passed."
