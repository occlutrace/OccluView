# 0001: Crate layer ranks

- Status: Accepted
- Date: 2026-12-16

## Context

OccluView splits geometry, data model, format, render, thumbnail, align,
contact, and application concerns across workspace crates. Without a machine
check, a low-level crate can start depending on a high-level one, creating
cycles and making the headless CLI or shell extension pull in the GUI.

## Decision

Every workspace crate has an integer rank in
`[workspace.metadata.layer-ranks]`. A crate may depend only on crates with a
strictly lower rank. `scripts/check-layer-ranks.py` reads `cargo metadata` and
fails when a member has no rank or depends on a crate at the same or a higher
rank.

Entry points occupy the top ranks, each strictly above the crates it depends
on: `occluview-app` is rank 6, above `occluview-tools` at rank 5, while
`occluview-cli` and `occluview-shell` sit at rank 5. Shared leaf libraries
(`occluview-geometry`, `occluview-i18n`, `occluview-update`) are rank 0.

## Consequences

- Dependency direction is reviewable and CI-enforced.
- New crates must be added to the rank table and the architecture map.
- A crate that needs a peer at the same rank is a signal to extract the shared
  contract into a lower-rank crate instead of adding a sideways dependency.
