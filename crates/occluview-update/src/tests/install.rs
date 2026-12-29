//! Installer verification and platform handoff tests.

use super::support::{sign, test_keypair};
use crate::download::sha256_hex;
use crate::install::verify_installer_with;
use crate::{AvailableUpdate, PlatformArtifact, UpdateError};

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
    let system_root = std::env::var_os("SystemRoot").expect("SystemRoot is set on Windows");
    let expected = std::path::Path::new(&system_root)
        .join("System32")
        .join("msiexec.exe");
    assert_eq!(
        program,
        expected.as_path(),
        "msiexec must come from %SystemRoot%\\System32"
    );
    assert_eq!(command.get_args().next(), Some(OsStr::new("/i")));
    assert_eq!(
        command.get_args().nth(1),
        Some(OsStr::new(r"C:\Temp\occluview.msi")),
        "the installer path must follow /i"
    );
}

#[cfg(target_os = "windows")]
#[test]
fn windows_system_root_validation_rejects_relative_and_traversing_paths() {
    let system_root = std::env::var_os("SystemRoot").expect("SystemRoot is set on Windows");
    assert!(crate::install::valid_windows_system_root(
        std::path::Path::new(&system_root)
    ));
    for invalid in [
        std::path::Path::new("Windows"),
        std::path::Path::new(""),
        std::path::Path::new(r"C:\Windows\..\Temp"),
    ] {
        assert!(
            !crate::install::valid_windows_system_root(invalid),
            "accepted invalid SystemRoot {invalid:?}"
        );
    }
}

#[test]
fn an_installer_swapped_after_download_is_caught_before_launch() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"the installer that was verified";
    let signature = sign(&keypair, payload);
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: "https://example.invalid/occluview.deb".to_string(),
            signature,
            sha256: sha256_hex(payload),
        }),
    };

    let dir = std::env::temp_dir().join(format!("occluview-update-swap-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir).expect("create the test directory");
    let installer = dir.join("occluview.deb");

    std::fs::write(&installer, payload).expect("write the verified installer");
    verify_installer_with(&update, &[pubkey.as_str()], &installer)
        .expect("the file that was downloaded verifies");

    std::fs::write(&installer, b"something else entirely").expect("swap the installer");
    let error = verify_installer_with(&update, &[pubkey.as_str()], &installer)
        .expect_err("a swapped installer must not reach the package installer");
    assert!(
        matches!(error, UpdateError::BadHash | UpdateError::BadSignature),
        "expected the swap to be caught, got {error}"
    );

    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn verify_installer_with_rejects_a_matching_payload_signed_by_an_untrusted_key() {
    let (_trusted_keypair, trusted_pubkey) = test_keypair();
    let (untrusted_keypair, _) = test_keypair();
    let payload = b"the installer bytes";
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: "https://example.invalid/occluview.deb".to_string(),
            signature: sign(&untrusted_keypair, payload),
            sha256: sha256_hex(payload),
        }),
    };

    let installer =
        std::env::temp_dir().join(format!("occluview-update-untrusted-{}", std::process::id()));
    std::fs::write(&installer, payload).expect("write the test installer");

    let result = verify_installer_with(&update, &[trusted_pubkey.as_str()], &installer);
    assert!(
        matches!(result, Err(UpdateError::BadSignature)),
        "a matching hash must not bypass signature verification, got {result:?}"
    );

    drop(std::fs::remove_file(&installer));
}

#[test]
fn verify_installer_without_platform_artifact_is_refused_before_opening_the_file() {
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: None,
    };
    let missing =
        std::env::temp_dir().join(format!("occluview-update-missing-{}", std::process::id()));
    drop(std::fs::remove_file(&missing));

    let result = verify_installer_with(&update, &[], &missing);
    assert!(
        matches!(result, Err(UpdateError::NoPlatformAsset)),
        "the missing artifact must be refused before file access, got {result:?}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_launcher_that_exits_nonzero_is_reported_as_a_launch_failure() {
    let missing = std::env::temp_dir().join(format!(
        "occluview-update-missing-installer-{}.deb",
        std::process::id()
    ));
    drop(std::fs::remove_file(&missing));

    let result = crate::install::launch_installer(&missing);
    assert!(
        matches!(result, Err(UpdateError::Io(_))),
        "a launcher that exits nonzero must not be reported as a started installer: {result:?}"
    );
}

/// A shell command of this platform.
fn shell(script: &str) -> std::process::Command {
    let (program, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    let mut command = std::process::Command::new(program);
    command.args([flag, script]);
    command
}

#[test]
fn a_launcher_that_fails_at_once_is_not_reported_as_started() {
    let settle = std::time::Duration::from_secs(20);
    let result = crate::install::spawn_and_watch(shell("exit 3"), settle);
    assert!(
        matches!(result, Err(UpdateError::Io(_))),
        "exit status 3 is a failed launch: {result:?}"
    );
    assert!(crate::install::spawn_and_watch(shell("exit 0"), settle).is_ok());

    // One still running after the watch ends counts as started.
    let slow = if cfg!(windows) {
        "ping -n 3 127.0.0.1 >NUL"
    } else {
        "sleep 2"
    };
    let settle = std::time::Duration::from_millis(100);
    assert!(crate::install::spawn_and_watch(shell(slow), settle).is_ok());
}
