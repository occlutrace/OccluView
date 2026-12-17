# occluview-tools

Workspace-private tool controllers, overlays, viewers, and platform integration
extracted from the OccluView desktop app so the app stays focused on
composition and state.

Rank: 5

## Dependencies and boundaries

- Runtime dependencies: `occluview-core`, `occluview-formats`,
  `occluview-geometry`, `occluview-mesh-edit` (with `robust-csg`),
  `occluview-align`, `occluview-contact`, `occluview-sculpt`,
  `occluview-render`, `occluview-ui`, and `occluview-update`, plus `eframe`,
  `egui`, `glam`, `rayon`, `serde`, `serde_json`, `thiserror`, and `tracing`.
  `raw-window-handle` is a runtime dependency for the single-instance handoff;
  `tracing-subscriber` is an optional `test-support` dependency. Platform
  crates for Linux, macOS, and Windows are target-specific dependencies.
- Belongs here: tool controllers and overlays for align, bridge split, contact,
  cut, measure, mesh editing, sculpt, layer overlays, viewer math, desktop
  integration, and the scene identity types shared with the workspace.
- Must not live here: app composition, workspace state and history, edit-mode
  sessions, persistence, bootstrap, or product-neutral geometry, format,
  renderer, and shared UI kernels (those stay in their lower-rank crates).
- Only `occluview-app` consumes this crate; it is not a public entry point.

## Tests

Run `cargo test -p occluview-tools --locked`.
