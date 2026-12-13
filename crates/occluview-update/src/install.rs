//! Installer verification and handoff to the OS.
//!
//! The installer is verified again on disk, then handed to `msiexec`, `xdg-open`
//! or `open`.

use std::path::Path;

use sha2::{Digest, Sha256};

use super::download::verify_signature;
use super::{AvailableUpdate, UpdateError, UPDATE_PUBKEYS};

/// Verify an installer on disk against the signed manifest.
///
/// # Errors
/// [`UpdateError`] on a missing asset, unreadable file, bad hash or bad signature.
pub fn verify_installer(update: &AvailableUpdate, installer: &Path) -> Result<(), UpdateError> {
    verify_installer_with(update, UPDATE_PUBKEYS, installer)
}

/// [`verify_installer`] with an injectable public key (tests).
///
/// # Errors
/// See [`verify_installer`].
pub fn verify_installer_with(
    update: &AvailableUpdate,
    pubkeys: &[&str],
    installer: &Path,
) -> Result<(), UpdateError> {
    let artifact = update
        .artifact
        .as_ref()
        .ok_or(UpdateError::NoPlatformAsset)?;
    let payload = std::fs::read(installer)?;

    let mut hasher = Sha256::new();
    hasher.update(&payload);
    let mut actual = String::with_capacity(64);
    for byte in hasher.finalize() {
        use std::fmt::Write as _;
        let _ = write!(actual, "{byte:02x}");
    }
    if actual != artifact.sha256 {
        return Err(UpdateError::BadHash);
    }
    verify_signature(pubkeys, &payload, artifact.signature.as_bytes())
}

/// Verify the installer again, then hand it to the OS.
///
/// # Errors
/// See [`verify_installer`] and [`launch_installer`].
pub fn verify_and_launch_installer(
    update: &AvailableUpdate,
    installer: &Path,
) -> Result<(), UpdateError> {
    verify_installer(update, installer)?;
    launch_installer(installer)
}

/// Build the macOS `LaunchServices` command only for package installer payloads.
#[cfg(target_os = "macos")]
pub(super) fn macos_installer_command(
    installer: &Path,
) -> Result<std::process::Command, UpdateError> {
    let is_package = installer
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pkg"));
    if !is_package {
        return Err(UpdateError::UnsupportedInstallerFormat);
    }

    let mut command = std::process::Command::new("/usr/bin/open");
    command.arg(installer);
    Ok(command)
}

/// Hand the verified installer to the OS: `msiexec /i`, `xdg-open` or `open`.
///
/// # Errors
/// Spawn failure, a non-`.pkg` macOS payload, or [`UpdateError::Unsupported`].
pub fn launch_installer(installer: &Path) -> Result<(), UpdateError> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("msiexec")
            .arg("/i")
            .arg(installer)
            .spawn()
            .map_err(UpdateError::Io)?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(installer)
            .spawn()
            .map_err(UpdateError::Io)?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        macos_installer_command(installer)?
            .spawn()
            .map_err(UpdateError::Io)?;
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = installer;
        Err(UpdateError::Unsupported)
    }
}
