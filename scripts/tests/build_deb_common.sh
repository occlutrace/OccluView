#!/usr/bin/env bash
release_profile_dir="release-unwind"
provenance_file="target/$release_profile_dir/.occluview-build-provenance"

require_release_binaries() {
  if [[ ! -x "target/$release_profile_dir/occluview" ||
    ! -x "target/$release_profile_dir/occluview-cli" ||
    ! -r "$provenance_file" ]]; then
    echo "SKIP: run install/linux/build-deb.sh once before this test" >&2
    exit 77
  fi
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
