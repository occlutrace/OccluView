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

## Checklist

- [ ] No new `unwrap`/`expect`/`panic`/`todo`/`unimplemented`/`dbg_macro` (workspace lints)
