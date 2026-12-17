# 0004: Release-unwind profile

- Status: Accepted
- Date: 2026-12-16

## Context

The default release profile uses `panic = "abort"`, which keeps binaries small
but cannot recover at UI, worker, or FFI boundaries. The desktop app, CLI, and
Windows COM shell need boundary guards to report failures instead of aborting
the process.

## Decision

Shipped binaries use the `release-unwind` profile, which inherits `release`
optimizations with `panic = "unwind"`. The default `release` profile keeps
`panic = "abort"` for local builds. `release-diagnostic` inherits `release`
with debug symbols and no stripping; `release-diagnostic-unwind` inherits
`release-diagnostic` and adds `panic = "unwind"` for boundary tests. COM entry
points keep `catch_unwind` guards because unwinding across `extern "system"`
still aborts.

## Consequences

- Packaging and release scripts must build with `--profile release-unwind`.
- Boundary guards can report worker or UI panics instead of terminating.
- The default local release profile is not the shipping artifact.
