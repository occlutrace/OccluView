# occluview-mesh-edit

Product-neutral mesh editing kernels plus the adapter that runs them on
`occluview-core` meshes.

Rank: 2

## Dependencies and boundaries

- Runtime dependencies: `occluview-core` and `occluview-geometry`, plus `earcutr`,
  `glam`, `thiserror`, and optional `manifold-csg` behind the `robust-csg` feature.
- Belongs here: selection and connected components, delete and crop, repair,
  hole filling, bridge split, plane and scene sections, orientation and normal
  recomputation, attribute remapping, and the core mesh adapter.
- The `scene` module computes world-space plane sections of a core `Scene`; the
  `robust` module is available only with `robust-csg`.
- Must not live here: UI or app state, rendering, file format readers or writers,
  platform code, or `unsafe` code.
- Higher-rank crates such as the app and CLI consume this crate; it must not
  depend on them.

## Tests

Run `cargo test -p occluview-mesh-edit --locked`.
