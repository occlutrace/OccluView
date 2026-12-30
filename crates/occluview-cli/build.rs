//! Windows VERSIONINFO for the console binary, `occluview-cli.exe`.

#![allow(
    clippy::print_stdout,
    reason = "Cargo build scripts communicate directives to Cargo on stdout"
)]

mod versioninfo {
    include!("../../build/windows_resource_helpers.rs");
    include!("../../build/windows_versioninfo.rs");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=../../build/windows_resource_helpers.rs");
    println!("cargo:rerun-if-changed=../../build/windows_versioninfo.rs");

    if !versioninfo::target_is_windows() {
        return Ok(());
    }

    let binary = versioninfo::VersionResource {
        file_type: "0x1L",
        description: "OccluView headless CLI",
        internal_name: "occluview-cli",
        original_filename: "occluview-cli.exe",
        icon: None,
    };
    let res_path = versioninfo::compile_version_resource("occluview-cli", &binary)?;
    println!(
        "cargo:rustc-link-arg-bin=occluview-cli={}",
        res_path.display()
    );
    Ok(())
}
