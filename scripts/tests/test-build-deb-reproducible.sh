#!/usr/bin/env bash
# Regression test for reproducible Debian packaging in install/linux/build-deb.sh.
# Run after one normal install/linux/build-deb.sh so the release binaries and
# their provenance exist.
# Usage: bash scripts/tests/test-build-deb-reproducible.sh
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

version="$(awk '
  $0 == "[workspace.package]" { in_section = 1; next }
  /^\[/ && in_section { exit }
  in_section && $1 == "version" {
    gsub(/"/, "", $3)
    print $3
    exit
  }
' Cargo.toml)"
if [[ -z "$version" ]]; then
  echo "could not read workspace version from Cargo.toml" >&2
  exit 1
fi

arch="$(dpkg --print-architecture 2>/dev/null || true)"
if [[ -z "$arch" ]]; then
  case "$(uname -m)" in
    x86_64) arch=amd64 ;;
    aarch64|arm64) arch=arm64 ;;
    *) arch="$(uname -m)" ;;
  esac
fi

package="target/deb/occluview_${version}_${arch}.deb"

debian_package_is_byte_reproducible() {
  local first second
  install/linux/build-deb.sh --no-build >/dev/null
  first="$(sha256sum "$package" | awk '{print $1}')"
  sleep 2
  install/linux/build-deb.sh --no-build >/dev/null
  second="$(sha256sum "$package" | awk '{print $1}')"
  if [[ "$first" != "$second" ]]; then
    echo "FAIL: $package is not byte reproducible: $first != $second" >&2
    exit 1
  fi
}

debian_package_is_byte_reproducible
echo "build-deb reproducible tests passed."
