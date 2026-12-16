# Changelog

All notable changes to OccluView are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.2.3] - 2026-10-23

### Added

- Native desktop workspace for opening, comparing, and editing dental 3D scans, with alignment and deviation maps, occlusal contact measurement, sculpting, bridge split, two independent scenes, and mesh editing and repair.
- Import of STL, PLY, OBJ, GLB, and OFF meshes, and export to binary STL, PLY, and OBJ.
- Windows Explorer thumbnail provider and preview handler, Linux file-manager thumbnailer, and optional signed and notarized Apple Silicon macOS packages.
- Headless `occluview-cli` commands: `thumbnail`, `convert`, `close-holes`, and `info`.
- Signed, offer-only update checks that verify the manifest and installer against a compiled-in minisign key and SHA-256.
- Private Align acceptance harness and receipt writer for maintainer-supplied reference cases.

### Changed

- Split the product into 14 ranked workspace crates with shared lints and machine-checked layer ranks.
- Bounded import and export paths, typed format errors, and explicit unit confirmation for ambiguous GLB files.
- Third-party notices are generated into `docs/legal/THIRD-PARTY-NOTICES.md` and shipped under their existing filenames in every package.

### Fixed

- Malformed scan files and unsupported inputs fail with typed errors instead of panicking.
- Stale or superseded background results are discarded before they reach the scene.
- Crash reports and logs omit scan paths and case identifiers.

[1.2.3]: https://github.com/occlutrace/OccluView/releases/tag/v1.2.3
