# occluview-contact

Geometric measurement and visualization of occlusal contacts, including signed
gap and penetration fields, color laws, hover classification, statistics, and
readouts.

Rank: 2

## Dependencies and boundaries

- Runtime dependencies: `occluview-geometry`, `glam`, and `rayon`. The geometry
  leaf is the only workspace crate dependency.
- Inputs are triangle soups in world coordinates, in millimeters. Triangle
  winding sets the opposing surface normal.
- Positive values are Euclidean gaps; negative values are local normal-projected
  penetration depth; values within the sign tolerance are gaps.
- Belongs here: contact field computation, per-vertex measurements, color stop
  laws (`TIGHTNESS`, `CLINICAL`), hover readings, texture packing, statistics,
  and formatted readouts. No physical force is estimated.
- Must not live here: rendering or GPU state, UI panels, app state, file formats,
  or scene editing.

## Tests

Run `cargo test -p occluview-contact --locked`.
