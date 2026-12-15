#!/usr/bin/env bash
# Validate built .deb packages: control metadata, payload paths, desktop and
# MIME entries, and the installed binary's diagnostics run.
# Usage: install/linux/check-deb.sh path/to/package.deb [...]
set -euo pipefail

if [[ "$#" -eq 0 ]]; then
  echo "usage: $0 path/to/occluview_VERSION_ARCH.deb [...]" >&2
  exit 2
fi

tmp_dirs=()
cleanup() {
  for dir in "${tmp_dirs[@]}"; do
    rm -rf "$dir"
  done
}
trap cleanup EXIT

require_path() {
  local root="$1"
  local rel="$2"
  if [[ ! -f "$root/$rel" || -L "$root/$rel" ]]; then
    echo "missing package path: $rel" >&2
    exit 1
  fi
}

require_executable() {
  local root="$1"
  local rel="$2"
  require_path "$root" "$rel"
  if [[ ! -x "$root/$rel" ]]; then
    echo "package path is not executable: $rel" >&2
    exit 1
  fi
}

check_ldd() {
  local bin="$1"
  if ! command -v ldd >/dev/null 2>&1; then
    echo "ldd not found; skipping shared-library resolution check for $bin"
    return
  fi

  local out="$2"
  ldd "$bin" > "$out"
  if grep -F "not found" "$out" >/dev/null; then
    cat "$out" >&2
    echo "unresolved shared library dependency in $bin" >&2
    exit 1
  fi
}

check_elf_arch() {
  local root="$1"
  local arch="$2"
  local rel="$3"
  local bin="$root/$rel"
  if ! command -v readelf >/dev/null 2>&1; then
    echo "readelf not found; skipping ELF machine check for $rel"
    return
  fi

  local expected
  case "$arch" in
    amd64) expected="X86-64" ;;
    arm64) expected="AArch64" ;;
    *) return ;;
  esac
  if ! readelf -h "$bin" | grep -F "Machine:" | grep -F "$expected" >/dev/null; then
    echo "package architecture $arch does not match the ELF machine of $bin" >&2
    exit 1
  fi
}

for deb in "$@"; do
  if [[ ! -f "$deb" ]]; then
    echo "Debian package not found: $deb" >&2
    exit 1
  fi

  tmp="$(mktemp -d)"
  tmp_dirs+=("$tmp")
  control="$tmp/control"
  root="$tmp/root"
  mkdir -p "$control" "$root"

  dpkg-deb --control "$deb" "$control"
  dpkg-deb -x "$deb" "$root"

  grep -Fxq "Package: occluview" "$control/control"
  grep -Eq '^Maintainer: Dental Cloud Technologies <[^<>[:space:]]+@occlutrace\.ai>$' "$control/control"
  grep -Eq '^Architecture: [A-Za-z0-9_-]+$' "$control/control"
  grep -Eq '^Version: [0-9][A-Za-z0-9.+~-]*$' "$control/control"
  grep -Eq '^Depends: .+' "$control/control"
  for required_dep in libegl1 libstdc++6 libxkbcommon-x11-0; do
    awk -v required_dep="$required_dep" -F': ' '
      $1 == "Depends" {
        count = split($2, tokens, ", ")
        for (i = 1; i <= count; i++) {
          if (tokens[i] == required_dep) {
            found = 1
          }
        }
      }
      END { exit !found }
    ' "$control/control" >/dev/null
  done
  grep -Fxq "Recommends: xdg-desktop-portal, libnotify-bin" "$control/control"

  sh -n "$control/postinst"
  sh -n "$control/postrm"
  grep -F "update-desktop-database" "$control/postinst" >/dev/null
  grep -F "update-mime-database" "$control/postinst" >/dev/null
  grep -F "gtk-update-icon-cache" "$control/postinst" >/dev/null
  grep -F "update-desktop-database" "$control/postrm" >/dev/null
  grep -F "update-mime-database" "$control/postrm" >/dev/null
  grep -F "gtk-update-icon-cache" "$control/postrm" >/dev/null

  require_executable "$root" "usr/bin/occluview"
  require_executable "$root" "usr/bin/occluview-cli"
  require_path "$root" "usr/share/applications/ai.occlutrace.OccluView.desktop"
  require_path "$root" "usr/share/metainfo/ai.occlutrace.OccluView.metainfo.xml"
  require_path "$root" "usr/share/mime/packages/occluview-mime.xml"
  require_path "$root" "usr/share/thumbnailers/ai.occlutrace.OccluView.thumbnailer"
  for icon_size in 16 22 24 32 48 64 128 256 512; do
    require_path "$root" "usr/share/icons/hicolor/${icon_size}x${icon_size}/apps/occluview.png"
  done
  require_path "$root" "usr/share/icons/hicolor/scalable/mimetypes/model-stl.svg"
  require_path "$root" "usr/share/icons/hicolor/scalable/mimetypes/model-obj.svg"
  require_path "$root" "usr/share/icons/hicolor/scalable/mimetypes/model-gltf-binary.svg"
  require_path "$root" "usr/share/icons/hicolor/scalable/mimetypes/application-x-ply.svg"
  require_path "$root" "usr/share/icons/hicolor/scalable/mimetypes/application-x-off.svg"
  require_path "$root" "usr/share/doc/occluview/README.md"
  require_path "$root" "usr/share/doc/occluview/copyright"
  require_path "$root" "usr/share/doc/occluview/changelog.gz"
  require_path "$root" "usr/share/man/man1/occluview.1.gz"
  require_path "$root" "usr/share/man/man1/occluview-cli.1.gz"
  require_path "$root" "usr/share/doc/occluview/NOTICE"
  require_path "$root" "usr/share/doc/occluview/THIRD-PARTY-NOTICES.md"
  require_path "$root" "usr/share/doc/occluview/THIRD-PARTY-NOTICES-NATIVE.md"
  require_path "$root" "usr/share/doc/occluview/docs/measurements.md"

  gzip -t "$root/usr/share/doc/occluview/changelog.gz"
  gzip -t "$root/usr/share/man/man1/occluview.1.gz"
  gzip -t "$root/usr/share/man/man1/occluview-cli.1.gz"
  package_arch="$(awk -F': ' '$1 == "Architecture" { print $2 }' "$control/control")"
  package_version="$(awk -F': ' '$1 == "Version" { print $2 }' "$control/control")"
  check_elf_arch "$root" "$package_arch" "usr/bin/occluview"
  check_elf_arch "$root" "$package_arch" "usr/bin/occluview-cli"
  # The metainfo is ordered newest first; this check compares the first entry.
  metainfo_release="$(sed -n 's:.*<release version="\([^"]*\)".*:\1:p' \
    "$root/usr/share/metainfo/ai.occlutrace.OccluView.metainfo.xml" | head -n1)"
  if [[ "$metainfo_release" != "$package_version" ]]; then
    echo "metainfo newest release '$metainfo_release' does not match package version '$package_version'" >&2
    exit 1
  fi
  grep -F "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/" "$root/usr/share/doc/occluview/copyright" >/dev/null
  grep -F "/usr/share/common-licenses/Apache-2.0" "$root/usr/share/doc/occluview/copyright" >/dev/null
  grep -F "THIRD-PARTY-NOTICES.md" "$root/usr/share/doc/occluview/copyright" >/dev/null
  grep -F "SIL OPEN FONT LICENSE" "$root/usr/share/doc/occluview/THIRD-PARTY-NOTICES.md" >/dev/null
  # Notices for the statically linked native components.
  for native in Manifold oneTBB Clipper2; do
    grep -F "$native" "$root/usr/share/doc/occluview/THIRD-PARTY-NOTICES-NATIVE.md" >/dev/null
  done

  grep -Fxq "Exec=occluview %F" "$root/usr/share/applications/ai.occlutrace.OccluView.desktop" >/dev/null
  grep -Fqx "MimeType=model/stl;model/obj;model/gltf-binary;application/x-ply;application/x-off;" "$root/usr/share/applications/ai.occlutrace.OccluView.desktop" >/dev/null
  grep -Fxq "Exec=occluview-cli thumbnail %i -o %o --size %s" "$root/usr/share/thumbnailers/ai.occlutrace.OccluView.thumbnailer" >/dev/null
  grep -Fqx "MimeType=model/stl;model/obj;model/gltf-binary;application/x-ply;application/x-off;" "$root/usr/share/thumbnailers/ai.occlutrace.OccluView.thumbnailer" >/dev/null

  if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$root/usr/share/applications/ai.occlutrace.OccluView.desktop"
  else
    echo "desktop-file-validate not found; skipping desktop entry validation"
  fi

  if command -v appstreamcli >/dev/null 2>&1; then
    appstreamcli validate --no-net "$root/usr/share/metainfo/ai.occlutrace.OccluView.metainfo.xml"
  else
    echo "appstreamcli not found; skipping AppStream validation"
  fi

  if command -v xmllint >/dev/null 2>&1; then
    xmllint --noout \
      "$root/usr/share/mime/packages/occluview-mime.xml" \
      "$root/usr/share/metainfo/ai.occlutrace.OccluView.metainfo.xml"
  else
    echo "xmllint not found; skipping XML validation"
  fi

  check_ldd "$root/usr/bin/occluview" "$tmp/occluview.ldd"
  check_ldd "$root/usr/bin/occluview-cli" "$tmp/occluview-cli.ldd"

  # ldd does not list the libraries wgpu loads at runtime. --diagnostics starts
  # the binary and writes a report, but exits 0 even when no adapter is usable.
  runtime_state="$tmp/runtime-state"
  mkdir -p "$runtime_state"
  if ! env XDG_STATE_HOME="$runtime_state" "$root/usr/bin/occluview" --diagnostics \
    >"$tmp/diagnostics.stdout" 2>"$tmp/diagnostics.stderr"; then
    cat "$tmp/diagnostics.stderr" >&2
    echo "installed graphics diagnostics failed for $deb" >&2
    exit 1
  fi

  if command -v lintian >/dev/null 2>&1; then
    lintian --fail-on error \
      --suppress-tags embedded-library,initial-upload-closes-no-bugs \
      "$deb"
  else
    echo "lintian not found; skipping Debian policy validation"
  fi

  echo "Debian package check passed: $deb"
done
