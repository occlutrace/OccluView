# occluview-update

Signed, offer-only update checks that fetch and verify `latest.json` and verify
downloaded installers without installing anything unrequested.

Rank: 0

## Dependencies and boundaries

- Runtime dependencies are external only: `minisign-verify`, `semver`, `serde`,
  `serde_json`, `sha2`, `thiserror`, `tracing`, and `ureq` with rustls.
- The crate imports no workspace crate. It is the only crate with an HTTP client
  and signature verification.
- Belongs here: release manifest fetch and parse, minisign signature checks,
  SHA-256 installer verification, and the verified installer handoff.
- Must not live here: UI dialogs or update notices (the app presents the offer),
  workspace crate dependencies, or automatic installation. Requests are HTTPS
  only, capped, and the download is verified before launch.
- The `fuzz` feature exposes untrusted-input parsers to the standalone fuzz crate.

## Tests

Run `cargo test -p occluview-update --locked`.
