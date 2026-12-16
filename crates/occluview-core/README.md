# occluview-core

Pure data model for OccluView: units, bounding boxes, mesh, scene, camera, and
errors.

Rank: 1

## Dependencies and boundaries

- Runtime dependencies: `occluview-geometry` (the only workspace crate),
  `glam`, `bytemuck`, `thiserror`, and `rayon`.
- Lengths are in millimeters, the world frame is right-handed with `+Y` up, and
  production code performs no I/O or platform calls.
- Belongs here: `Mesh` and vertex data with bounds and BVH, `Scene` and
  `SceneMesh` layers, `SceneMeshId`, units and `UnitInterpretation`, camera and
  framing math, and core errors.
- The `test-support` feature exposes shared test helpers without enabling them in
  normal builds.
- Must not live here: file parsing or export, mesh editing kernels, rendering,
  GPU code, app or UI state, or platform/OS integration.

## Tests

Run `cargo test -p occluview-core --locked`.
