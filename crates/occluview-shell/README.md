# occluview-shell

Windows COM shell extension that provides Explorer thumbnails, a preview handler,
and shell self-registration.

Rank: 5

## Dependencies and boundaries

- Runtime dependencies: `occluview-core`, `occluview-render`, `occluview-formats`,
  `occluview-i18n`, `occluview-thumbnail`, and `occluview-geometry`, plus `glam`,
  `pollster`, `thiserror`, and `tracing`.
- The crate builds an `rlib` and a Windows `cdylib`. COM entry points guard against
  unwinding, and COM components and registration are compiled behind
  `#[cfg(windows)]`. Non-Windows builds expose a no-op association refresh.
- The `diagnostic-logs` feature is compiled only into the private diagnostic
  package.
- Belongs here: the thumbnail provider, preview handler, preview scene and menu,
  shell registration, supported-extension contracts, and the association refresh.
- Must not live here: file readers or writers, rendering pipelines, geometry
  kernels, UI of the desktop app, or any dependency on `occluview-app`.

## Tests

Run `cargo test -p occluview-shell --locked`. The crate is absent from
`default-members`; use `-p` or `--workspace` to include it.
