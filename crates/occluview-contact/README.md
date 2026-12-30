# occluview-contact

Geometric measurement and visualization of occlusal contacts, including signed
gap and penetration fields, color laws, hover classification, statistics, and
readouts.

Rank: 2

## Dependencies and boundaries

- Runtime dependencies: `occluview-geometry`, `occluview-i18n`, `glam`, and
  `rayon`.
- Inputs are triangle soups in world coordinates, in millimeters. Triangle
  winding sets the opposing surface normal.
- Positive values are Euclidean gaps; negative values are local normal-projected
  penetration depth; values within the sign tolerance are gaps.
- Gaps are searched up to the search radius. Penetration has no depth limit: past
  the radius a vertex is measured when the opposing surface winds around it, so a
  vertex outside the opposing scan, or past its open rim, stays unmeasured.
- Belongs here: contact field computation, per-vertex measurements, color stop
  laws (`TIGHTNESS`, `CLINICAL`), hover readings, texture packing, statistics,
  and formatted readouts. No physical force is estimated.
- Must not live here: rendering or GPU state, UI panels, app state, file formats,
  or scene editing.

## Tests

Run `cargo test -p occluview-contact --locked`.
