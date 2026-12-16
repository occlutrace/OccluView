# occluview-align

Scan-to-scan rigid registration and signed deviation metrology for dental meshes.

Rank: 4

## Dependencies and boundaries

- Runtime dependencies: `occluview-geometry`, `glam`, and `rayon`.
- `occluview-formats` is a dev-dependency only, used by test fixtures through the
  formats reader. It is not a runtime dependency.
- Geometry is borrowed and only the exclusion mask is written.
- Belongs here: alignment inputs and profiles, rigid transforms, pair fitting,
  alignment search and confidence, search controls and observability, deviation
  maps and ramp colors, display maps, statistics, and exclusion masks.
- Must not live here: UI or worker orchestration, rendering, file format readers
  or writers, thumbnail generation, or app state.

## Tests

Run `cargo test -p occluview-align --locked`.
