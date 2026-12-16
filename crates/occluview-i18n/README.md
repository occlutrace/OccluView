# occluview-i18n

Shared Fluent catalogs, locale resolution, and number formatting for the viewer
and the shell.

Rank: 0

## Dependencies and boundaries

- Runtime dependencies: `fluent-bundle`, `unic-langid`, `sys-locale`, and
  `thiserror`. The crate imports no workspace crate.
- Belongs here: embedded Fluent catalogs under `i18n/`, language tag resolution,
  catalog lookup with English fallback, and locale number formatting.
- Must not live here: UI widgets, app or shell state, rendering, file formats, or
  platform window code. Both the app and the shell depend on this leaf, and the
  shell cannot depend on the app.
- The catalogs in `i18n/*.ftl` are the shared source for the supported locales.

## Tests

Run `cargo test -p occluview-i18n --locked`. The crate is not a default member,
so select it by name or use `--workspace`.
