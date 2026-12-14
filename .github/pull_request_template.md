## Summary

## Changes

## Testing

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo fmt --check --manifest-path fuzz/Cargo.toml`
- [ ] `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- [ ] `cargo test --workspace --all-targets --locked`
- [ ] `cargo test --workspace --doc --all-features --locked`
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked`
- [ ] `cargo deny check`
- [ ] `python3 scripts/check-layer-ranks.py`
- [ ] `python3 -m unittest discover -s scripts/tests -p 'test_*.py' -v`
- [ ] `for test in scripts/tests/test-*.sh; do bash "$test"; done`

## Checklist

- [ ] No new `unwrap`/`expect`/`panic`/`todo`/`unimplemented`/`dbg_macro` (workspace lints)
- [ ] Any skipped GPU or platform check is marked skipped, not passed.
