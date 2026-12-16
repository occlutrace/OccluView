#!/usr/bin/env bash
# Test for caller-independent Debian package modes in install/linux/build-deb.sh.
# Run after one normal install/linux/build-deb.sh so the release binaries and
# their provenance exist.
# Usage: bash scripts/tests/test-build-deb-umask.sh
# Exit 77 means the release binaries are absent; a runner must treat it as skipped, not passed.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$repo_root"

source "$repo_root/scripts/tests/build_deb_common.sh"
require_release_binaries

package="$(deb_package_path)"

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
