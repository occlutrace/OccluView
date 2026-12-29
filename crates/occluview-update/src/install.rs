//! Installer verification and handoff to the OS: `msiexec`, `xdg-open` or `open`.

use std::path::Path;

use super::download::{read_artifact, sha256_hex};
use super::signature::verify_signature;
use super::{AvailableUpdate, MAX_ARTIFACT_BYTES, UPDATE_PUBKEYS, UpdateError};

/// Verify an installer on disk against the signed manifest.
///
/// # Errors
/// [`UpdateError`] for a missing platform asset, an unreadable or oversized
/// file, or a hash or signature mismatch.
pub fn verify_installer(update: &AvailableUpdate, installer: &Path) -> Result<(), UpdateError> {
    verify_installer_with(update, UPDATE_PUBKEYS, installer)
}

/// Verify an installer against an explicit key list instead of [`UPDATE_PUBKEYS`].
///
/// # Errors
/// Same as [`verify_installer`].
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
/// # Errors
/// Verification failures, launcher failures, or an unsupported installer.
pub fn verify_and_launch_installer(
    update: &AvailableUpdate,
    installer: &Path,
) -> Result<(), UpdateError> {
    verify_installer(update, installer)?;
    launch_installer(installer)
}

/// Build the Linux launcher command.
#[cfg(target_os = "linux")]
pub(super) fn linux_installer_command(installer: &Path) -> std::process::Command {
    let mut command = std::process::Command::new("xdg-open");
    command.arg(installer);
    command
}

/// Run the launcher to completion and require a successful exit status.
///
/// `spawn` only proves the launcher process exists; `xdg-open` and `open`
/// report a missing handler or a refused open with a nonzero exit status
/// after starting.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run_installer_command(mut command: std::process::Command) -> Result<(), UpdateError> {
    let status = command.status().map_err(UpdateError::Io)?;
    if status.success() {
        Ok(())
    } else {
        Err(launch_failed())
    }
}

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

/// How long the installer may take to fail before it counts as started. It shows its own
/// window and stays running, so only an early exit is a failed launch.
#[cfg(target_os = "windows")]
const INSTALLER_SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

/// Start `command` and report a launcher that exits with a failure within `settle`.
#[cfg(any(target_os = "windows", test))]
pub(super) fn spawn_and_watch(
    mut command: std::process::Command,
    settle: std::time::Duration,
) -> Result<(), UpdateError> {
    let mut child = command.spawn().map_err(UpdateError::Io)?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait().map_err(UpdateError::Io)? {
            Some(status) if status.success() => return Ok(()),
            Some(_) => return Err(launch_failed()),
            None if started.elapsed() >= settle => return Ok(()),
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
fn launch_failed() -> UpdateError {
    UpdateError::Io(std::io::Error::other("the system installer did not start"))
}

pub(super) fn launch_installer(installer: &Path) -> Result<(), UpdateError> {
    #[cfg(target_os = "windows")]
    {
        spawn_and_watch(windows_installer_command(installer)?, INSTALLER_SETTLE)
    }
    #[cfg(target_os = "linux")]
    {
        run_installer_command(linux_installer_command(installer))
    }
    #[cfg(target_os = "macos")]
    {
        run_installer_command(macos_installer_command(installer)?)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = installer; // The installer path is unused on unsupported platforms.
        Err(UpdateError::Unsupported)
    }
}

/// Build the installer command from `%SystemRoot%\System32`, not a `PATH` lookup;
/// a relative, traversing or incomplete system root is refused.
#[cfg(target_os = "windows")]
pub(super) fn windows_installer_command(
    installer: &Path,
) -> Result<std::process::Command, UpdateError> {
    let system_root = std::env::var_os("SystemRoot").ok_or(UpdateError::Unsupported)?;
    let system_root = Path::new(&system_root);
    if !valid_windows_system_root(system_root) {
        return Err(UpdateError::Unsupported);
    }
    let mut command = std::process::Command::new(system_root.join("System32").join("msiexec.exe"));
    command.arg("/i").arg(installer);
    Ok(command)
}

#[cfg(target_os = "windows")]
pub(super) fn valid_windows_system_root(root: &Path) -> bool {
    use std::path::Component;

    root.is_absolute()
        && root.components().all(|component| {
            matches!(
                component,
                Component::Prefix(_) | Component::RootDir | Component::Normal(_)
            )
        })
        && root.join("System32").join("msiexec.exe").is_file()
}
