//! Windows resource embedding for the `occluview` GUI binary.
//! Shared VERSIONINFO and `rc.exe` helpers are `include!`d from
//! `build/windows_resource_helpers.rs` and `build/windows_versioninfo.rs`.

#![allow(
    clippy::print_stdout,
    reason = "The build script writes cargo directives to stdout."
)]

use std::env;
use std::error::Error;
use std::path::PathBuf;

/// VERSIONINFO and `rc.exe` helpers shared with the other two Windows build scripts.
mod versioninfo {
    include!("../../build/windows_resource_helpers.rs");
    include!("../../build/windows_versioninfo.rs");
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=../../build/windows_resource_helpers.rs");
    println!("cargo:rerun-if-changed=../../build/windows_versioninfo.rs");

    println!("cargo:rerun-if-changed=assets/windows/occluview.ico");

    if !versioninfo::target_is_windows() {
        return Ok(());
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let icon = manifest_dir
        .join("assets/windows/occluview.ico")
        .display()
        .to_string();
    let resource = versioninfo::VersionResource {
        file_type: "0x1L",
        description: "OccluView 3D Viewer",
        internal_name: "occluview",
        original_filename: "occluview.exe",
        icon: Some(&icon),
    };
    let res_path = versioninfo::compile_version_resource("occluview", &resource)?;
    println!("cargo:rustc-link-arg-bin=occluview={}", res_path.display());
    Ok(())
}
