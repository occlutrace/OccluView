# occluview-ui

Shared UI primitives, theme tokens, icons, localization runtime, and presentation
settings for the OccluView desktop app.

Rank: 4

## Dependencies and boundaries

- Runtime dependencies: `occluview-core`, `occluview-formats`, and
  `occluview-i18n`, plus `egui`, `resvg`, `serde`, `serde_json`, `anyhow`,
  `fluent-bundle`, `sys-locale`, and `tracing`.
- The crate owns the accessible custom controls, chip and toggle buttons, modal
  surfaces, icon rasterization, palette tokens, scale bar math, interaction hint
  catalog, Fluent locale manager, and shared presentation settings enums.
- `build.rs` validates English Fluent catalog key parity and generates the
  `message_id!` macro from the shared `occluview-i18n` catalogs.
- Belongs here: presentation primitives and localized UI text shared by app UI
  surfaces; the vendored icon set lives under `assets/icons/`.
- Must not live here: app state, panels, scene or workspace controllers, platform
  integration, or file format and geometry kernels.

## Tests

Run `cargo test -p occluview-ui --locked`. The crate is not a default member,
so select it by name or use `--workspace`.
