//! Windows VERSIONINFO resource for `occluview_shell.dll`.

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

    let resource = versioninfo::VersionResource {
        file_type: "0x2L",
        description: "OccluView Explorer shell extension",
        internal_name: "occluview_shell",
        original_filename: "occluview_shell.dll",
        icon: None,
    };
    let res_path = versioninfo::compile_version_resource("occluview_shell", &resource)?;
    println!("cargo:rustc-link-arg-cdylib={}", res_path.display());
    Ok(())
}
