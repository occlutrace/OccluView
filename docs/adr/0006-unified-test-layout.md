# 0006: Unified test layout

- Status: Accepted
- Date: 2026-12-16

## Context

Tests were spread across `*_tests.rs` files, `tests.rs` files, and `tests/`
directories. Large test files and oversized test functions made review and
targeted execution harder, and new tests could choose any of three layouts.

## Decision

Unit tests for module `foo` live in `foo/tests.rs`, splitting into
`foo/tests/<topic>.rs` when the file exceeds 550 lines. `*_tests.rs` names are
not allowed. Integration tests live in `crates/<crate>/tests/`. Shared fixtures
live in the crate's `test_support` module or an integration-test support
module. Test files stay at or below 550 lines and test functions at or below 100
lines. `scripts/check-test-layout.py` enforces these limits in CI.

## Consequences

- Test placement is predictable across crates.
- Large suites are split by scenario instead of growing one file.
- Test count is preserved; refactoring tests may not reduce coverage.
