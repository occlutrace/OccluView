//! Windows resource embedding for the `occluview` GUI binary.
//! Shared VERSIONINFO and `rc.exe` helpers are `include!`d from
//! `build/windows_resource_helpers.rs` and `build/windows_versioninfo.rs`.

#![allow(
    clippy::print_stdout,
    reason = "The build script writes cargo directives to stdout."
)]

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// VERSIONINFO and `rc.exe` helpers shared with the other two Windows build scripts.
mod versioninfo {
    include!("../../build/windows_resource_helpers.rs");
    include!("../../build/windows_versioninfo.rs");
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=../../build/windows_resource_helpers.rs");
    println!("cargo:rerun-if-changed=../../build/windows_versioninfo.rs");

    println!("cargo:rerun-if-changed=assets/windows/occluview.ico");

    let target_is_windows = env::var_os("CARGO_CFG_WINDOWS").is_some();
    if !target_is_windows {
        return Ok(());
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    let icon_path = manifest_dir.join("assets/windows/occluview.ico");
    let rc_path = out_dir.join("occluview.rc");
    let res_path = out_dir.join("occluview.res");

    fs::write(&rc_path, windows_resource_script(&icon_path)?)?;

    let rc_exe = versioninfo::find_resource_compiler()?;
    let status = Command::new(rc_exe)
        .arg("/nologo")
        .arg(format!("/fo{}", res_path.display()))
        .arg(&rc_path)
        .status()?;
    if !status.success() {
        return Err(format!("rc.exe failed while compiling {}", rc_path.display()).into());
    }

    println!("cargo:rustc-link-arg-bin=occluview={}", res_path.display());
    Ok(())
}

fn windows_resource_script(icon_path: &Path) -> Result<String, Box<dyn Error>> {
    let version = env::var("CARGO_PKG_VERSION")?;
    let version_parts = versioninfo::version_tuple(&version);
    let icon = icon_path.display().to_string().replace('\\', "\\\\");
    Ok(format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
 FILEVERSION {major},{minor},{patch},0
 PRODUCTVERSION {major},{minor},{patch},0
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
 FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Dental Cloud Technologies\0"
      VALUE "FileDescription", "OccluView 3D Viewer\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "occluview\0"
      VALUE "LegalCopyright", "Copyright (c) Dental Cloud Technologies and contributors\0"
      VALUE "OriginalFilename", "occluview.exe\0"
      VALUE "ProductName", "OccluView 3D Viewer\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        major = version_parts.0,
        minor = version_parts.1,
        patch = version_parts.2,
    ))
}
