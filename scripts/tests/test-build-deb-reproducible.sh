#!/usr/bin/env bash
# Test for reproducible Debian packaging in install/linux/build-deb.sh.
# Run after one normal install/linux/build-deb.sh so the release binaries and
# their provenance exist.
# Usage: bash scripts/tests/test-build-deb-reproducible.sh
# Exit 77 means the release binaries are absent; a runner must treat it as skipped, not passed.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$repo_root"

source "$repo_root/scripts/tests/build_deb_common.sh"
require_release_binaries

package="$(deb_package_path)"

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
