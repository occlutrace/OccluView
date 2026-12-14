//! Installer verification and handoff to the OS: `msiexec`, `xdg-open` or `open`.

use std::path::Path;

use super::download::{read_artifact, sha256_hex};
use super::signature::verify_signature;
use super::{AvailableUpdate, UpdateError, MAX_ARTIFACT_BYTES, UPDATE_PUBKEYS};

/// Verify an installer on disk against the signed manifest.
///
/// # Errors
///
/// [`UpdateError::NoPlatformAsset`] when the release has no artifact for this
/// platform, [`UpdateError::Io`] when the file cannot be read,
/// [`UpdateError::ArtifactTooLarge`] when it exceeds the installer size limit,
/// [`UpdateError::BadHash`] when its SHA-256 differs, and
/// [`UpdateError::BadSignature`] when its signature does not verify.
pub fn verify_installer(update: &AvailableUpdate, installer: &Path) -> Result<(), UpdateError> {
    verify_installer_with(update, UPDATE_PUBKEYS, installer)
}

/// Verify an installer against an explicit key list instead of [`UPDATE_PUBKEYS`].
///
/// The file is read into memory because the signature covers all of it.
///
/// # Errors
///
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
    let payload = read_artifact(installer, MAX_ARTIFACT_BYTES)?;

    if sha256_hex(&payload) != artifact.sha256 {
        return Err(UpdateError::BadHash);
    }
    verify_signature(pubkeys, &payload, artifact.signature.as_bytes())
}

/// Verify the installer, then hand it to the OS.
///
/// Returns after spawning the installer; the process is not waited for.
///
/// # Errors
///
/// See [`verify_installer`]; spawn failures are [`UpdateError::Io`], a
/// non-`.pkg` macOS payload is [`UpdateError::UnsupportedInstallerFormat`], and
/// a platform with no handoff is [`UpdateError::Unsupported`].
pub fn verify_and_launch_installer(
    update: &AvailableUpdate,
    installer: &Path,
) -> Result<(), UpdateError> {
    verify_installer(update, installer)?;
    launch_installer(installer)
}

/// Build the `/usr/bin/open` command for a `.pkg` payload.
///
/// # Errors
///
/// [`UpdateError::UnsupportedInstallerFormat`] for any other extension.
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

/// Hand an installer to the OS: `msiexec /i`, `xdg-open`, or `open`.
///
/// The caller is responsible for verification; prefer
/// [`verify_and_launch_installer`].
///
/// # Errors
///
/// Spawn failure, a non-`.pkg` macOS payload, or [`UpdateError::Unsupported`].
fn launch_installer(installer: &Path) -> Result<(), UpdateError> {
    #[cfg(target_os = "windows")]
    {
        windows_installer_command(installer)?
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

/// Build the installer command from `%SystemRoot%\System32`, not a `PATH` lookup.
///
/// # Errors
///
/// [`UpdateError::Unsupported`] when `SystemRoot` is not set.
#[cfg(target_os = "windows")]
pub(super) fn windows_installer_command(
    installer: &Path,
) -> Result<std::process::Command, UpdateError> {
    let system_root = std::env::var_os("SystemRoot").ok_or(UpdateError::Unsupported)?;
    let mut command = std::process::Command::new(
        Path::new(&system_root).join("System32").join("msiexec.exe"),
    );
    command.arg("/i").arg(installer);
    Ok(command)
}
