# occluview-formats

Readers and writers for the supported scan formats, with format probing,
dispatch, unit interpretation, and import memory accounting.

Rank: 3

## Dependencies and boundaries

- Runtime dependencies: `occluview-core` (the only workspace crate), `glam`,
  `rayon`, `serde`, `serde_json`, `thiserror`, `tracing`, and `image`.
- Readers cover STL, PLY, OBJ, OFF, and GLB; `.gltf` and 3MF are deferred. Writers
  produce binary STL, binary little-endian PLY, OBJ, and textured GLB.
- Units are reported, not applied. Readers return `FormatError` on malformed
  input instead of panicking.
- Belongs here: probing, dispatch, canonical readers, GLB construction in memory,
  export writers under `write/`, companion texture lookup, and import memory
  limits.
- Must not live here: scene state, mesh editing kernels, rendering, UI code,
  shell integration, or applying an operator-confirmed unit; the core scene layer
  owns that confirmation.
- The `fuzz` feature exposes untrusted-input parsers to the fuzz crate, and the
  Windows target dependency covers overwrite export.

## Tests

Run `cargo test -p occluview-formats --locked`.
