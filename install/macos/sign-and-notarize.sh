#!/usr/bin/env bash
# Signs, notarizes and staples the macOS release artifacts.
# Run after build-app.sh; outputs land in $CARGO_TARGET_DIR/macos.
# Requires OCCLUVIEW_MACOS_APP_IDENTITY, OCCLUVIEW_MACOS_INSTALLER_IDENTITY,
# OCCLUVIEW_NOTARY_KEY_PATH, OCCLUVIEW_NOTARY_KEY_ID, OCCLUVIEW_NOTARY_ISSUER.
# Both identities must be reachable through the keychain search list.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root"
if [[ "$(uname -s)" != Darwin ]]; then
  echo "sign-and-notarize.sh requires macOS" >&2
  exit 1
fi
for name in OCCLUVIEW_MACOS_APP_IDENTITY OCCLUVIEW_MACOS_INSTALLER_IDENTITY \
  OCCLUVIEW_NOTARY_KEY_PATH OCCLUVIEW_NOTARY_KEY_ID OCCLUVIEW_NOTARY_ISSUER; do
  if [[ -z "${!name:-}" ]]; then
    echo "$name is required" >&2
    exit 2
  fi
done

cargo_target_dir="${CARGO_TARGET_DIR:-$repo_root/target}"
if [[ "$cargo_target_dir" != /* ]]; then
  cargo_target_dir="$repo_root/$cargo_target_dir"
fi
output_dir="$cargo_target_dir/macos"
app="$output_dir/OccluView.app"
if [[ ! -d "$app" ]]; then
  echo "missing $app; run build-app.sh first" >&2
  exit 1
fi
version="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Contents/Info.plist")"
dmg="$output_dir/OccluView-$version-aarch64.dmg"
pkg="$output_dir/OccluView-$version-aarch64.pkg"

codesign --force --timestamp --options runtime \
  --sign "$OCCLUVIEW_MACOS_APP_IDENTITY" "$app/Contents/Helpers/occluview-cli"
codesign --force --timestamp --options runtime \
  --sign "$OCCLUVIEW_MACOS_APP_IDENTITY" "$app"
codesign --verify --deep --strict --verbose=2 "$app"

submit_for_notarization() {
  local artifact="$1" result status id
  result="$(xcrun notarytool submit "$artifact" \
    --key "$OCCLUVIEW_NOTARY_KEY_PATH" \
    --key-id "$OCCLUVIEW_NOTARY_KEY_ID" \
    --issuer "$OCCLUVIEW_NOTARY_ISSUER" \
    --wait --timeout 45m --output-format json)"
  status="$(plutil -extract status raw -o - - <<<"$result")"
  id="$(plutil -extract id raw -o - - <<<"$result")"
  if [[ "$status" != Accepted ]]; then
    echo "notarization of $(basename "$artifact") ended as '$status' (submission $id)" >&2
    xcrun notarytool log "$id" \
      --key "$OCCLUVIEW_NOTARY_KEY_PATH" \
      --key-id "$OCCLUVIEW_NOTARY_KEY_ID" \
      --issuer "$OCCLUVIEW_NOTARY_ISSUER" >&2 || true
    exit 1
  fi
}

staple_artifact() {
  xcrun stapler staple "$1"
  xcrun stapler validate "$1"
}

notarize() {
  submit_for_notarization "$1"
  staple_artifact "$1"
}

# The app is notarized as a zip and stapled in place, so a copy or an installed
# app carries its own ticket instead of relying on the container's.
app_zip="$output_dir/OccluView-$version-aarch64-app.zip"
ditto -c -k --keepParent "$app" "$app_zip"
submit_for_notarization "$app_zip"
xcrun stapler staple "$app"
xcrun stapler validate "$app"
rm -f "$app_zip"

bash install/macos/build-dmg.sh --no-build
codesign --force --timestamp --sign "$OCCLUVIEW_MACOS_APP_IDENTITY" "$dmg"

bash install/macos/build-pkg.sh --no-build
productsign --timestamp --sign "$OCCLUVIEW_MACOS_INSTALLER_IDENTITY" "$pkg" "$pkg.signed"
mv -f "$pkg.signed" "$pkg"
pkgutil --check-signature "$pkg"

notarize "$dmg"
notarize "$pkg"

spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
spctl --assess --type install --verbose=2 "$pkg"
printf 'Signed, notarized and stapled: %s\n' "$dmg" "$pkg"
