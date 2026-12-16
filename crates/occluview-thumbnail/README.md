# occluview-thumbnail

Platform-neutral thumbnail pipeline that loads geometry, renders RGBA8 thumbnails,
caches results, and falls back to a placeholder.

Rank: 4

## Dependencies and boundaries

- Runtime dependencies: `occluview-core`, `occluview-formats`, and
  `occluview-render`, plus `glam`, `pollster`, `sha2`, `thiserror`, and `tracing`.
- Belongs here: thumbnail rendering from a path or borrowed stream, decimating
  fast readers for large inputs, cache keys and attempt variants, placeholders,
  stream reading, and file or memory caps.
- Inputs above the memory or file caps are rejected before parsing. Inputs are
  read through `occluview-formats`, and pixel lookups use metadata, content
  hashes, and the stream hash.
- Must not live here: Windows COM integration or Explorer registration, GUI
  panels, app state, alignment, or contact metrology. Canonical format readers
  and the renderer stay in their own crates.

## Tests

Run `cargo test -p occluview-thumbnail --locked`.
