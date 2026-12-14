use crate::UpdateError;

#[cfg(target_os = "macos")]
#[test]
fn macos_pkg_handoff_uses_launch_services_and_rejects_disk_images() {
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

/// Every update failure renders an operator sentence that names no crate.
#[test]
fn every_update_error_variant_renders_an_operator_message() {
    let variants = [
        UpdateError::Http("the server returned 503".to_string()),
        UpdateError::BadSignature,
        UpdateError::BadHash,
        UpdateError::BadManifest("missing version".to_string()),
        UpdateError::NoPlatformAsset,
        UpdateError::Io(std::io::Error::other("the download stopped early")),
        UpdateError::UnsafeDownloadDir("/tmp".to_string()),
        UpdateError::Unsupported,
        UpdateError::UnsupportedInstallerFormat,
    ];
    for variant in &variants {
        assert!(!update_error_variant_name(variant).is_empty());
        let message = variant.to_string();
        assert!(!message.trim().is_empty(), "empty message for {variant:?}");
        assert!(
            !message.contains("occlu-") && !message.contains("occlu_"),
            "operator message names an internal crate: {message:?}"
        );
    }
}

/// Names every variant so a new one cannot be added without a case here.
fn update_error_variant_name(error: &UpdateError) -> &'static str {
    match error {
        UpdateError::Http(_) => "Http",
        UpdateError::BadSignature => "BadSignature",
        UpdateError::BadHash => "BadHash",
        UpdateError::BadManifest(_) => "BadManifest",
        UpdateError::NoPlatformAsset => "NoPlatformAsset",
        UpdateError::Io(_) => "Io",
        UpdateError::UnsafeDownloadDir(_) => "UnsafeDownloadDir",
        UpdateError::Unsupported => "Unsupported",
        UpdateError::UnsupportedInstallerFormat => "UnsupportedInstallerFormat",
    }
}
