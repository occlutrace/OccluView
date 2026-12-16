#!/usr/bin/env bash
release_profile_dir="release-unwind"
provenance_file="target/$release_profile_dir/.occluview-build-provenance"

require_release_binaries() {
  local cargo_target_dir="${CARGO_TARGET_DIR:-target}"
  local viewer="$cargo_target_dir/$release_profile_dir/occluview"
  local cli="$cargo_target_dir/$release_profile_dir/occluview-cli"
  local provenance="$cargo_target_dir/$release_profile_dir/.occluview-build-provenance"
  if [[ -x "$viewer" && -x "$cli" && -r "$provenance" ]]; then
    return 0
  fi

  local fixture_root="$PWD/target/test-release-fixture"
  local fixture_profile="$fixture_root/$release_profile_dir"
  mkdir -p "$fixture_profile"
  for binary in occluview occluview-cli; do
    printf '#!/bin/sh\nexit 0\n' > "$fixture_profile/$binary"
    chmod 0755 "$fixture_profile/$binary"
  done
  local version revision diff_hash viewer_digest cli_digest
  version="$(awk '
    $0 == "[workspace.package]" { in_section = 1; next }
    /^\[/ && in_section { exit }
    in_section && $1 == "version" {
      gsub(/"/, "", $3)
      print $3
      exit
    }
  ' Cargo.toml)"
  revision="$(git rev-parse HEAD)"
  diff_hash="$(git diff --binary HEAD -- | sha256sum | awk '{print $1}')"
  viewer_digest="$(sha256sum "$fixture_profile/occluview" | awk '{print $1}')"
  cli_digest="$(sha256sum "$fixture_profile/occluview-cli" | awk '{print $1}')"
  cat > "$fixture_profile/.occluview-build-provenance" <<PROVENANCE
version=$version
revision=$revision
tracked_diff_sha256=$diff_hash
feature_profile=default
viewer_sha256=$viewer_digest
cli_sha256=$cli_digest
PROVENANCE
  export CARGO_TARGET_DIR="$fixture_root"
  echo "NOTE: using synthetic release binaries for Debian package script tests" >&2
}

deb_package_path() {
  local version arch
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

  echo "target/deb/occluview_${version}_${arch}.deb"
}
