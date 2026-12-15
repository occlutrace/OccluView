#!/usr/bin/env bash
# Regression test for caller-independent Debian package modes in install/linux/build-deb.sh.
# Run after one normal install/linux/build-deb.sh so the release binaries and
# their provenance exist.
# Usage: bash scripts/tests/test-build-deb-umask.sh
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

build_with_umask() {
  local mask="$1"
  (umask "$mask"; install/linux/build-deb.sh --no-build >/dev/null)
  sha256sum "$package" | awk '{print $1}'
}

first="$(build_with_umask 022)"
second="$(build_with_umask 077)"
if [[ "$first" != "$second" ]]; then
  echo "FAIL: $package depends on the caller umask: $first != $second" >&2
  exit 1
fi

contents="$(dpkg-deb --contents "$package")"
if ! grep -Eq '^-rw-r--r-- .* (\./)?usr/share/doc/occluview/changelog\.gz$' <<< "$contents"; then
  echo "FAIL: changelog.gz is not mode 0644" >&2
  exit 1
fi
if ! grep -Eq '^-rw-r--r-- .* (\./)?usr/share/man/man1/occluview\.1\.gz$' <<< "$contents"; then
  echo "FAIL: occluview.1.gz is not mode 0644" >&2
  exit 1
fi
control_contents="$(dpkg-deb --ctrl-tarfile "$package" | tar -tvf -)"
if ! grep -Eq '^-rw-r--r-- .* \./control$' <<< "$control_contents"; then
  echo "FAIL: DEBIAN/control is not mode 0644" >&2
  exit 1
fi

echo "build-deb umask tests passed."
