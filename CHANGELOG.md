# Changelog

All notable changes to OccluView are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Press `P` in the contact view to pin the reading at the pointer.
- Release packaging runs the reusable checks on the release commit before publishing.
- `occluview-cli convert` and `close-holes` accept `--units mm|m` for glTF files.

### Changed

- Confirming meters for an ambiguous GLB stores the mesh in millimeters and keeps the
  layer placement. Close Holes, Repair and the Sculpt depth limit apply millimeter
  thresholds directly.
- Contact hover and contact map treat a missing measurement as no data instead of a gap.
- Separate refuses copies that would exceed the memory budget.
- The import memory estimate reserves sidecar texture space only when a sidecar exists.

### Fixed

- Exports keep the requested file name and no longer replace the input when the name repeats the extension.
- ASCII STL files with several solids load every solid; concave polygon faces are triangulated
  without adding surface; STL export refuses a mesh with no triangles.
- Texture size and pixel data can no longer disagree; editing keeps a declared UV channel.
- Import diagnostics no longer contain text taken from the file.
- The thumbnail cache key includes a content fingerprint.
- GPU error recovery stays available while a dialog is open, Bridge Split slice requests are
  re-armed after a failed render, and interactive Preview waits for the GPU with a deadline.
- The texture fuzz dictionary parses, so the scheduled fuzz run starts.

### Removed

- The Criterion benchmark suite, its nightly workflow and the benchmark and measurement
  documents, the architecture decision records, and the private acceptance harness.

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
- The repository history uses focused Conventional Commits. The `v1.2.3` tag
  stays on its original commit.

### Fixed

- The geometry surface-index cancellation test is scheduler-independent and uses
  a deterministic checkpoint hook.
- Optional Windows/macOS/Unix cleanup paths treat best-effort failures explicitly
  and log cleanup errors at debug level.
- Dependency lockfile refreshed for patched `zip`, `rustls`, and workspace
  dependencies.

## [1.2.3] - 2026-10-23

### Added

- Native desktop workspace for opening, comparing, and editing dental 3D scans,
  with alignment and deviation maps, occlusal contact measurement, sculpting,
  bridge split, two independent scenes, and mesh editing and repair.
- Import of STL, PLY, OBJ, GLB, and OFF meshes, and export to binary STL, PLY,
  and OBJ.
- Windows Explorer thumbnail provider and preview handler, Linux file-manager
  thumbnailer, and optional signed and notarized Apple Silicon macOS packages.
- Headless `occluview-cli` commands: `thumbnail`, `convert`, `close-holes`, and
  `info`.
- Signed, offer-only update checks that verify the manifest and installer
  against a compiled-in minisign key and SHA-256.
- Private Align acceptance harness and receipt writer for maintainer-supplied
  reference cases.

### Changed

- Split the product into 14 ranked workspace crates with shared lints and
  machine-checked layer ranks.
- Bounded import and export paths, typed format errors, and explicit unit
  confirmation for ambiguous GLB files.
- Third-party notices are generated into `docs/legal/THIRD-PARTY-NOTICES.md`
  and shipped under their existing filenames in every package.

### Fixed

- Malformed scan files and unsupported inputs fail with typed errors instead of
  panicking.
- Stale or superseded background results are discarded before they reach the
  scene.
- Crash reports and logs omit scan paths and case identifiers.

[Unreleased]: https://github.com/occlutrace/OccluView/compare/v1.2.4...HEAD
[1.2.4]: https://github.com/occlutrace/OccluView/compare/v1.2.3...v1.2.4
[1.2.3]: https://github.com/occlutrace/OccluView/releases/tag/v1.2.3
