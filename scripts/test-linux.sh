#!/bin/bash
# Runs cargo test with the Lavapipe Vulkan ICD so GPU suites execute.
# Usage: scripts/test-linux.sh <cargo test args...>
#   scripts/test-linux.sh -p occluview-render --lib
#   scripts/test-linux.sh -p occluview-app --lib
#
# The portable default invokes Cargo directly. A host may opt into its local
# scheduler with OCCLUVIEW_HEAVY_WRAPPER=/path/to/heavy.sh; that wrapper must
# pass Cargo's exit status through unchanged.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

icd="${OCCLUVIEW_VK_ICD:-}"
if [ -z "$icd" ]; then
  icd="$(find /usr/share/vulkan/icd.d -name '*lvp*.json' -print -quit 2>/dev/null || true)"
fi
if [ -z "$icd" ] || [ ! -f "$icd" ]; then
  if [ -n "${OCCLUVIEW_VK_ICD:-}" ]; then
    echo "test-linux: OCCLUVIEW_VK_ICD is not a file: $OCCLUVIEW_VK_ICD" >&2
  else
    echo "test-linux: no Lavapipe ICD found under /usr/share/vulkan/icd.d." >&2
    echo "test-linux: install mesa-vulkan-drivers or set OCCLUVIEW_VK_ICD." >&2
  fi
  exit 2
fi

# The Vulkan loader needs a writable XDG_RUNTIME_DIR even when no display is
# used. Create a private directory when the caller sets none.
if [[ -z "${XDG_RUNTIME_DIR:-}" ]]; then
  XDG_RUNTIME_DIR="$(mktemp -d -t occluview-xdg-XXXXXX)"
  export XDG_RUNTIME_DIR
  trap 'rm -rf -- "$XDG_RUNTIME_DIR"' EXIT
fi
export VK_ICD_FILENAMES="$icd"
export WGPU_BACKEND="${WGPU_BACKEND:-vulkan}"
# Make GPU tests fail when no adapter is present instead of passing vacuously.
export OCCLUVIEW_REQUIRE_GPU_TESTS=1
unset DISPLAY WAYLAND_DISPLAY

if [[ -n "${OCCLUVIEW_HEAVY_WRAPPER:-}" ]]; then
  if [[ ! -x "$OCCLUVIEW_HEAVY_WRAPPER" ]]; then
    echo "test-linux: OCCLUVIEW_HEAVY_WRAPPER is not executable: $OCCLUVIEW_HEAVY_WRAPPER" >&2
    exit 2
  fi
  "$OCCLUVIEW_HEAVY_WRAPPER" cargo test --locked "$@"
else
  cargo test --locked "$@"
fi
