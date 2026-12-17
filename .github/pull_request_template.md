## Summary

## Changes

## Testing

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo fmt --check --manifest-path fuzz/Cargo.toml`
- [ ] `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- [ ] `cargo test --workspace --all-targets --locked`
- [ ] `cargo test --workspace --doc --all-features --locked`
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked`
- [ ] `cargo deny --all-features check`
- [ ] `python3 scripts/check-layer-ranks.py`
- [ ] `python3 scripts/check-module-limits.py`
- [ ] `python3 scripts/check-comment-hygiene.py`
- [ ] `python3 scripts/check-commit-messages.py`
- [ ] `cargo machete`
- [ ] `python3 -m unittest discover -s scripts/tests -p 'test_*.py' -v`
- [ ] `for test in scripts/tests/test-*.sh; do status=0; bash "$test" || status=$?; case $status in 0) ;; 77) echo "skipped: $test";; *) exit $status;; esac; done`

## Checklist

- [ ] No new `unwrap`/`expect`/`panic`/`todo`/`unimplemented`/`dbg_macro`/`print_stdout`/`print_stderr` (workspace lints)
- [ ] Any skipped GPU or platform check is marked skipped, not passed.
