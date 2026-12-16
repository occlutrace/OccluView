#[allow(
    dead_code,
    reason = "shared helper; each build script calls a different subset"
)]
pub(super) struct VersionResource<'a> {
    pub(super) file_type: &'a str,
    pub(super) description: &'a str,
    pub(super) internal_name: &'a str,
    pub(super) original_filename: &'a str,
}

#[allow(
    dead_code,
    reason = "shared helper; each build script calls a different subset"
)]
pub(super) fn compile_version_resource(
    file_name: &str,
    resource: &VersionResource<'_>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    let rc_exe = find_resource_compiler()?;
    let rc_path = out_dir.join(format!("{file_name}.rc"));
    let res_path = out_dir.join(format!("{file_name}.res"));
    fs::write(&rc_path, resource_script(resource)?)?;
    let status = std::process::Command::new(&rc_exe)
        .arg("/nologo")
        .arg(format!("/fo{}", res_path.display()))
        .arg(&rc_path)
        .status()?;
    if !status.success() {
        return Err(format!("rc.exe failed while compiling {}", rc_path.display()).into());
    }
    Ok(res_path)
}

#[allow(
    dead_code,
    reason = "shared helper; each build script calls a different subset"
)]
fn resource_script(resource: &VersionResource<'_>) -> Result<String, Box<dyn std::error::Error>> {
    let version = env::var("CARGO_PKG_VERSION")?;
    let version_parts = version_tuple(&version);
    // FILEOS is Windows NT, translation US English Unicode.
    Ok(format!(
        r#"1 VERSIONINFO
 FILEVERSION {major},{minor},{patch},0
 PRODUCTVERSION {major},{minor},{patch},0
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE {file_type}
 FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Dental Cloud Technologies\0"
      VALUE "FileDescription", "{description}\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "{internal_name}\0"
      VALUE "LegalCopyright", "Copyright (c) Dental Cloud Technologies and contributors\0"
      VALUE "OriginalFilename", "{original_filename}\0"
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
        file_type = resource.file_type,
        description = resource.description,
        internal_name = resource.internal_name,
        original_filename = resource.original_filename,
    ))
}
