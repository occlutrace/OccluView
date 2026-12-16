# occluview-geometry

Geometry constants, vector and triangle math, sculpt tip falloffs, and
nearest-surface queries over triangle soups.

Rank: 0

## Dependencies and boundaries

- Runtime dependency: `glam` only. The crate imports no workspace crate.
- Values use the caller's coordinate and length units; `_mm` names assume
  millimeters.
- Belongs here: shared geometry constants, vector and triangle helpers,
  `TipStamp` falloffs, and the `surface` queries over triangle soups.
- Must not live here: I/O, `unsafe`, rendering, UI, scene or mesh storage, file
  formats, or product-specific state.
- Other crates may build on this leaf without pulling in a higher layer.

## Tests

Run `cargo test -p occluview-geometry --locked`. The crate is not a default
member, so select it by name or use `--workspace`.
