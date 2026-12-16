# occluview-render

wgpu renderer shared by the live GUI viewport, the shell preview pane, and the
offscreen thumbnail path.

Rank: 3

## Dependencies and boundaries

- Runtime dependencies: `occluview-core` and `occluview-geometry`, plus `wgpu`,
  `bytemuck`, `glam`, `thiserror`, and `tracing`.
- `occluview-contact` and `naga` are dev-dependencies for renderer tests, not
  runtime dependencies.
- WGSL sources live in `shaders/`; the crate forbids `unsafe`.
- Belongs here: the `Renderer`, offscreen targets and prepared scenes, camera
  and cut-view matrices, mesh uniforms, clipping, contact field textures,
  textures, and sculpt cursor feedback.
- Must not live here: app widgets or scene state, file format parsing, format
  dispatch, shell integration, thumbnail caching or placeholders, and contact
  metrology kernels.

## Tests

Run `cargo test -p occluview-render --locked`.
