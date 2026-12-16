# occluview-app

Desktop viewer library and the `occluview` binary, built with egui and wgpu.

Rank: 6

## Dependencies and boundaries

- Runtime dependencies include `occluview-tools`, `occluview-ui`,
  `occluview-align`, `occluview-contact`, `occluview-core`,
  `occluview-mesh-edit`, `occluview-formats`, and `occluview-render`.
- `occluview-mesh-edit` is enabled with its `robust-csg` feature. Platform crates
  for Linux, macOS, and Windows are target-specific dependencies of
  `occluview-tools`.
- Belongs here: desktop composition, scene and workspace state, edit mode,
  persistence, bootstrap, and platform-neutral app wiring.
- Tool controllers and overlays (align, bridge split, contact, cut, measure,
  mesh editor, sculpt, layers overlay, viewer, desktop integration) live in the
  workspace-private `occluview-tools` crate.
- Must not live here: product-neutral geometry or mesh-edit kernels, format
  readers and writers, renderer internals, shared UI primitives, theme tokens,
  icons, or the localization runtime (those live in `occluview-ui`), or the
  Windows COM shell extension. Those stay in their lower-rank crates.
- No other workspace crate may depend on this crate; it is a top-level consumer.

## Tests

Run `cargo test -p occluview-app --locked`.
