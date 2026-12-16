# occluview-cli

Headless `occluview-cli` binary for thumbnails, format conversion, hole closing,
and mesh statistics.

Rank: 5

## Dependencies and boundaries

- Runtime dependencies: `occluview-core`, `occluview-mesh-edit`,
  `occluview-formats`, `occluview-render`, and `occluview-thumbnail`, plus
  `anyhow`, `tracing-subscriber`, and `image`.
- The crate has a binary target only; its crate root is `src/main.rs`.
- Belongs here: argument parsing, subcommands (`thumbnail`, `convert`,
  `close-holes`, `info`), PNG output, exit codes, and stderr diagnostics.
- Must not live here: GUI or egui code, the desktop app, shell integration, new
  format parsers, geometry or mesh editing kernels, or thumbnail rendering
  internals. It calls the lower-rank crates for those.
- Windows builds use a write-through file replacement for thumbnail publication.

## Tests

Run `cargo test -p occluview-cli --locked`.
