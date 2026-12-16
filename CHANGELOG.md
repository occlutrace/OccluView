# Changelog

All notable changes to OccluView are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.2.4] - 2026-12-16

### Added

- Crate READMEs, architecture decision records, crate-level API docs, module docs,
  and REUSE license metadata.
- Canary toolchain, weekly Miri, scheduled fuzzing, and nightly benchmark workflows.
- Criterion benchmarks for mesh editing, contact fields, thumbnails, and CPU render
  preparation; benchmarks now cover at least 15 cases across eight crates.
- Typed error enums for workspace transfer, workspace commands, graphics preflight,
  i18n catalog loading, and offscreen readback.

### Changed

- Internal refactoring with no user-visible behavior change: crate layout and
  module grouping, function decomposition, unified test layout, typed UI metrics,
  Python lint/type configuration, and stricter Clippy, allow, and must-use lints.
- Shared presentation and locale code moved to `occluview-ui` and tool
  controllers, overlays, and platform integration moved to `occluview-tools`;
  each desktop crate stays within the production-source size and root-module
  limits.
- The clean history on `main-clean` replaces the development log with focused
  Conventional Commits. The `v1.2.3` tag stays on its original commit.

### Fixed

- The geometry surface-index cancellation test is scheduler-independent and uses
  a deterministic checkpoint hook.
- Optional Windows/macOS/Unix cleanup paths treat best-effort failures explicitly
  and log cleanup errors at debug level.
- Dependency lockfile refreshed for patched `zip`, `rustls`, and workspace
  dependencies.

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

[Unreleased]: https://github.com/occlutrace/OccluView/compare/v1.2.4...HEAD
[1.2.4]: https://github.com/occlutrace/OccluView/compare/v1.2.3...v1.2.4
[1.2.3]: https://github.com/occlutrace/OccluView/releases/tag/v1.2.3
