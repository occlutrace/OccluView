//! Expose the optional `test-support` feature as a crate-local cfg alias.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(test_support)");
    if std::env::var_os("CARGO_FEATURE_TEST_SUPPORT").is_some() {
        println!("cargo:rustc-cfg=test_support");
    }
}
