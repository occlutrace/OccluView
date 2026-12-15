OccluView for Apple Silicon: build and signing notes
====================================================

The local app is ad-hoc signed; the DMG and package are unsigned. None of the
three is notarized. They are not release artifacts, and macOS may block them
when downloaded with quarantine metadata. A maintainer with Apple Developer
credentials must sign the app with Developer ID Application, sign the installer
with Developer ID Installer, notarize and staple the distributed artifacts, then
publish them through the release workflow. Do not remove quarantine as a
distribution substitute.

Build from a native Apple Silicon Mac with Rust 1.98.0, CMake, and Xcode command-line tools:
  bash install/macos/build-app.sh
  bash install/macos/build-dmg.sh --no-build
  bash install/macos/build-pkg.sh --no-build
For Developer ID signing and notarization run bash install/macos/sign-and-notarize.sh with the OCCLUVIEW_* variables listed in the script header.
