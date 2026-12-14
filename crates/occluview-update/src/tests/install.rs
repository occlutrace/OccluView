#[cfg(target_os = "macos")]
#[test]
fn macos_pkg_handoff_uses_launch_services_and_rejects_disk_images() {
    use crate::UpdateError;

    let package = std::path::Path::new("/tmp/occluview-update.pkg");
    let command = crate::install::macos_installer_command(package).expect("a .pkg is installable");
    assert_eq!(command.get_program().to_str(), Some("/usr/bin/open"));
    assert_eq!(
        command.get_args().next(),
        Some(std::ffi::OsStr::new("/tmp/occluview-update.pkg"))
    );

    assert!(matches!(
        crate::install::macos_installer_command(std::path::Path::new("/tmp/occluview-update.dmg")),
        Err(UpdateError::UnsupportedInstallerFormat)
    ));
}

#[cfg(target_os = "windows")]
#[test]
fn windows_handoff_runs_the_system_msiexec_and_not_a_path_lookup() {
    use std::ffi::OsStr;

    let command =
        crate::install::windows_installer_command(std::path::Path::new(r"C:\Temp\occluview.msi"))
            .expect("SystemRoot names the system directory");
    let program = std::path::Path::new(command.get_program());
    assert!(
        program.is_absolute(),
        "msiexec must come from the system directory, not the search path"
    );
    assert_eq!(program.file_name(), Some(OsStr::new("msiexec.exe")));
    assert_eq!(command.get_args().next(), Some(OsStr::new("/i")));
}
