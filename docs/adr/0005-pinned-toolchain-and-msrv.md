# 0005: Pinned toolchain and MSRV

- Status: Accepted
- Date: 2026-12-16

## Context

Compiler and Clippy behavior changes between Rust releases. The workspace uses
edition 2024 and a strict lint table, and every supported package must build
with the same compiler that CI verifies.

## Decision

- `rust-toolchain.toml` pins the workspace toolchain to Rust 1.98.0.
- `Cargo.toml` sets `rust-version = "1.98"`, matching the pinned toolchain.
- CI runs fmt, Clippy, docs, and tests with 1.98.0; separate canary jobs run
  Clippy and tests on stable and beta without blocking merges.
- `clippy.toml` sets `msrv = "1.98"` so MSRV-aware lints agree with the
  manifest.

## Consequences

- Toolchain updates are explicit changes to both files and CI pins.
- Newer compiler diagnostics are discovered by the weekly canary workflow.
- `#[expect]` attributes are kept only for lints that fire on the pinned and
  stable toolchains; version-fragile suppressions use `#[allow]` with a reason.
