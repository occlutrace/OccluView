# occluview-sculpt

Surface sculpting kernel with brush sessions, fairing, shape preservation, and
topology state over caller-supplied welded meshes.

Rank: 1

## Dependencies and boundaries

- Runtime dependencies: `occluview-geometry`, `glam`, and optional `rayon`.
  `occluview-geometry` is the only workspace crate dependency.
- The default `parallel` feature enables parallel remesh upkeep and sparse fairing
  rows; disabling it uses single-threaded loops.
- Inputs are `f32` millimeters and internal geometry uses `f64`.
- Belongs here: sculpt sessions, brush dabs, fairing, flattening, respace, remesh
  policy, shape preservation, and surface topology helpers.
- Must not live here: UI, renderer, file formats, app state, worker or frame
  orchestration, I/O, or `unsafe` code.

## Tests

Run `cargo test -p occluview-sculpt --locked`.
