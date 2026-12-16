#!/usr/bin/env bash
# Build the Debian package for the workspace version.
# Usage: install/linux/build-deb.sh [--no-build]
set -euo pipefail
umask 022

build_release=1
for arg in "$@"; do
  case "$arg" in
    --no-build)
      build_release=0
      ;;
    *)
      echo "usage: $0 [--no-build]" >&2
      exit 2
      ;;
  esac
done

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root"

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

# Both binaries use the release-unwind profile so the sculpt worker keeps its
# panic boundary.
cargo_target_dir="${CARGO_TARGET_DIR:-target}"
if [[ "$cargo_target_dir" != /* ]]; then
  cargo_target_dir="$repo_root/$cargo_target_dir"
fi
release_profile_dir="$cargo_target_dir/release-unwind"
release_viewer="$release_profile_dir/occluview"
release_cli="$release_profile_dir/occluview-cli"
provenance_file="$release_profile_dir/.occluview-build-provenance"
feature_profile=default

source_revision="$(git rev-parse HEAD 2>/dev/null || true)"
source_diff_hash=unavailable
if [[ -n "$source_revision" ]] && command -v sha256sum >/dev/null 2>&1; then
  if ! source_diff_hash="$(git diff --binary HEAD -- | sha256sum | awk '{print $1}')"; then
    source_diff_hash=unavailable
  fi
else
  source_revision=unavailable
fi

# SHA-256 of each shipped binary, recorded in the provenance file and rechecked
# under --no-build.
binary_digest() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

write_build_provenance() {
  local temporary viewer_digest cli_digest
  viewer_digest="$(binary_digest "$release_viewer")"
  cli_digest="$(binary_digest "$release_cli")"
  temporary="$(mktemp "${provenance_file}.tmp.XXXXXX")"
  {
    printf 'version=%s\n' "$version"
    printf 'revision=%s\n' "$source_revision"
    printf 'tracked_diff_sha256=%s\n' "$source_diff_hash"
    printf 'feature_profile=%s\n' "$feature_profile"
    printf 'viewer_sha256=%s\n' "$viewer_digest"
    printf 'cli_sha256=%s\n' "$cli_digest"
  } > "$temporary"
  mv -f "$temporary" "$provenance_file"
}

validate_release_provenance() {
  if [[ ! -x "$release_viewer" || ! -x "$release_cli" ]]; then
    echo "--no-build requires both release binaries; run without --no-build" >&2
    exit 1
  fi
  if [[ ! -r "$provenance_file" ]]; then
    echo "--no-build requires $provenance_file; run without --no-build" >&2
    exit 1
  fi
  if [[ "$source_revision" == unavailable || "$source_diff_hash" == unavailable ]]; then
    echo "cannot verify checkout provenance for --no-build; run without --no-build" >&2
    exit 1
  fi
  for expected in \
    "version=$version" \
    "revision=$source_revision" \
    "tracked_diff_sha256=$source_diff_hash" \
    "feature_profile=$feature_profile" \
    "viewer_sha256=$(binary_digest "$release_viewer")" \
    "cli_sha256=$(binary_digest "$release_cli")"
  do
    if ! grep -Fqx "$expected" "$provenance_file"; then
      echo "release binaries are stale or were built with different features; run without --no-build" >&2
      exit 1
    fi
  done
}

if [[ "$build_release" -eq 1 ]]; then
  cargo build --locked --profile release-unwind -p occluview-app -p occluview-cli
  if [[ ! -x "$release_viewer" || ! -x "$release_cli" ]]; then
    echo "Cargo release build did not produce both OccluView binaries" >&2
    exit 1
  fi
  write_build_provenance
else
  validate_release_provenance
fi

arch="$(dpkg --print-architecture 2>/dev/null || true)"
if [[ -z "$arch" ]]; then
  case "$(uname -m)" in
    x86_64) arch=amd64 ;;
    aarch64|arm64) arch=arm64 ;;
    *) arch="$(uname -m)" ;;
  esac
fi

pkg_root="target/deb/occluview_${version}_${arch}"
rm -rf "$pkg_root"
mkdir -p \
  "$pkg_root/DEBIAN" \
  "$pkg_root/usr/bin" \
  "$pkg_root/usr/share/applications" \
  "$pkg_root/usr/share/icons/hicolor/scalable/mimetypes" \
  "$pkg_root/usr/share/metainfo" \
  "$pkg_root/usr/share/mime/packages" \
  "$pkg_root/usr/share/man/man1" \
  "$pkg_root/usr/share/thumbnailers" \
  "$pkg_root/usr/share/doc/occluview"
mkdir -p "$pkg_root/usr/share/doc/occluview/docs"

install -m 0755 "$release_viewer" "$pkg_root/usr/bin/occluview"
install -m 0755 "$release_cli" "$pkg_root/usr/bin/occluview-cli"
# Full hicolor app-icon set; small sizes are needed by docks and app switchers.
for icon_size in 16 22 24 32 48 64 128 256 512; do
  install -D -m 0644 \
    "install/assets/icons/hicolor/${icon_size}x${icon_size}/apps/occluview.png" \
    "$pkg_root/usr/share/icons/hicolor/${icon_size}x${icon_size}/apps/occluview.png"
done
# Per-type file icon, installed under each freedesktop MIME icon name.
for mime_icon in \
  model-stl \
  model-obj \
  model-gltf-binary \
  application-x-ply \
  application-x-off
do
  install -m 0644 install/assets/file-icons/occluview-3d.svg \
    "$pkg_root/usr/share/icons/hicolor/scalable/mimetypes/${mime_icon}.svg"
done

install -m 0644 install/linux/ai.occlutrace.OccluView.desktop \
  "$pkg_root/usr/share/applications/ai.occlutrace.OccluView.desktop"
install -m 0644 install/linux/ai.occlutrace.OccluView.metainfo.xml \
  "$pkg_root/usr/share/metainfo/ai.occlutrace.OccluView.metainfo.xml"
install -m 0644 install/linux/occluview-mime.xml \
  "$pkg_root/usr/share/mime/packages/occluview-mime.xml"
install -m 0644 install/linux/ai.occlutrace.OccluView.thumbnailer \
  "$pkg_root/usr/share/thumbnailers/ai.occlutrace.OccluView.thumbnailer"
install -m 0644 README.md "$pkg_root/usr/share/doc/occluview/README.md"
install -m 0644 docs/measurements.md "$pkg_root/usr/share/doc/occluview/docs/measurements.md"
install -m 0644 install/linux/copyright "$pkg_root/usr/share/doc/occluview/copyright"
# The Apache NOTICE and the generated third-party attributions travel with
# the statically linked binary; the copyright file points at them.
install -m 0644 NOTICE "$pkg_root/usr/share/doc/occluview/NOTICE"
install -m 0644 docs/legal/THIRD-PARTY-NOTICES.md \
  "$pkg_root/usr/share/doc/occluview/THIRD-PARTY-NOTICES.md"
# The C++ geometry kernel and its own dependencies are statically linked and
# invisible to every Cargo tool, so their notices are carried by hand.
install -m 0644 docs/legal/THIRD-PARTY-NOTICES-NATIVE.md \
  "$pkg_root/usr/share/doc/occluview/THIRD-PARTY-NOTICES-NATIVE.md"
gzip -9 -n -c install/linux/occluview.1 \
  > "$pkg_root/usr/share/man/man1/occluview.1.gz"
gzip -9 -n -c install/linux/occluview-cli.1 \
  > "$pkg_root/usr/share/man/man1/occluview-cli.1.gz"
chmod 0644 \
  "$pkg_root/usr/share/man/man1/occluview.1.gz" \
  "$pkg_root/usr/share/man/man1/occluview-cli.1.gz"
# Changelog date: SOURCE_DATE_EPOCH, else the source commit date.
release_epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || true)}"
if [[ -z "$release_epoch" ]]; then
  echo "no SOURCE_DATE_EPOCH and no Git history; cannot date the package" >&2
  exit 1
fi
# Debian expects RFC 2822 in the trailer.
release_date_rfc="$(LC_ALL=C date -u -d "@$release_epoch" '+%a, %d %b %Y %H:%M:%S +0000')"
# dpkg-deb stamps the ar header and clamps tar mtimes to this epoch.
export SOURCE_DATE_EPOCH="$release_epoch"

cat <<CHANGELOG | gzip -9 -n > "$pkg_root/usr/share/doc/occluview/changelog.gz"
occluview ($version) stable; urgency=medium

  * Release OccluView $version.

 -- Dental Cloud Technologies <support@occlutrace.ai>  $release_date_rfc
CHANGELOG
chmod 0644 "$pkg_root/usr/share/doc/occluview/changelog.gz"

installed_size="$(du -sk "$pkg_root/usr" | awk '{ print $1 }')"
cat > "$pkg_root/DEBIAN/control" <<CONTROL
Package: occluview
Version: $version
Section: graphics
Priority: optional
Architecture: $arch
Maintainer: Dental Cloud Technologies <support@occlutrace.ai>
Installed-Size: $installed_size
Depends: libc6, libgcc-s1, libstdc++6, libx11-6, libxcb1, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-cursor0, libwayland-egl1, libvulkan1, libegl1, desktop-file-utils, shared-mime-info, hicolor-icon-theme
Recommends: xdg-desktop-portal, libnotify-bin
Homepage: https://occlutrace.ai
Description: advanced Mesh Repair and Mesh Editing for dental CAD
 OccluView is a native desktop dental CAD workspace for inspection, editing,
 repair, alignment, export, and file-manager thumbnails.
CONTROL
chmod 0644 "$pkg_root/DEBIAN/control"

cat > "$pkg_root/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q /usr/share/icons/hicolor || true
fi
exit 0
POSTINST

cp "$pkg_root/DEBIAN/postinst" "$pkg_root/DEBIAN/postrm"

chmod 0755 "$pkg_root/DEBIAN/postinst" "$pkg_root/DEBIAN/postrm"

out_dir="target/deb"
mkdir -p "$out_dir"
# xz compresses smaller than gzip and dpkg-deb has read it since 1.15.6.
dpkg-deb --build --root-owner-group -Zxz \
  "$pkg_root" "$out_dir/occluview_${version}_${arch}.deb"
# Last stdout line is the path of the built package.
echo "$out_dir/occluview_${version}_${arch}.deb"
