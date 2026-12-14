## Summary

## Changes

## Testing

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo fmt --check --manifest-path fuzz/Cargo.toml`
- [ ] `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- [ ] `cargo test --workspace --all-targets --locked`
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked`

## Checklist

- [ ] No new `unwrap`/`expect`/`panic`/`todo` (workspace lints)
