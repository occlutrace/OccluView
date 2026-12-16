# 0002: Manifold geometry kernel

- Status: Accepted
- Date: 2026-12-16

## Context

Bridge splitting, hole closing, and robust booleans need watertight results
where triangle soups are self-intersecting or non-manifold. A pure mesh-only
implementation is not reliable enough for those cases, while the rest of the
editing pipeline must stay deterministic and testable without native code.

## Decision

Use the bundled `manifold-csg` kernel behind the optional `robust-csg` feature
of `occluview-mesh-edit`. The mesh-edit crate keeps its pure triangle-mesh
algorithms and its core adapter independent of the native kernel. The desktop
application and `occluview-tools` enable `robust-csg`; other crates and isolated
library tests keep the feature off unless requested.

## Consequences

- Building the app requires CMake and a C++ compiler for the bundled kernel.
- Pure mesh editing remains available without native dependencies.
- Both paths are covered by mesh-edit tests; feature-gated tests cover the
  robust path.
