//! Signed, offer-only update checks. Releases publish a `latest.json` manifest
//! and detached minisign signatures; the client verifies the manifest, compares
//! versions, and offers an update. After consent it verifies the installer's
//! SHA-256 and signature before handing it to the platform installer.

#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::format_collect
    )
)]

mod download;
mod install;

use std::collections::BTreeMap;
use std::time::Duration;

pub use download::{check_for_update, check_with, download_update, download_with};
pub use install::{
    launch_installer, verify_and_launch_installer, verify_installer, verify_installer_with,
};

/// Stable asset URL of the update manifest on the latest GitHub release.
pub const MANIFEST_URL: &str =
    "https://github.com/occlutrace/OccluView/releases/latest/download/latest.json";
/// Detached minisign signature of [`MANIFEST_URL`].
pub const MANIFEST_SIG_URL: &str =
    "https://github.com/occlutrace/OccluView/releases/latest/download/latest.json.minisig";
/// Minisign public key that signs release manifests and artifacts.
pub const UPDATE_PUBKEY: &str = "RWRoIIL40qxwrFOI5OeCx0Fcf1ClUksy36PrIZrdKkGhQq2kFOtITQnq";

/// Every key an installed copy accepts; the list permits staged key rotation.
pub const UPDATE_PUBKEYS: &[&str] = &[UPDATE_PUBKEY];

/// Manifest platform keys the release workflow publishes. Must match
/// `scripts/write-latest-json.py`; a target without an entry has no installable
/// update.
pub const PUBLISHED_PLATFORMS: &[&str] = &["windows-x86_64", "linux-x86_64", "macos-aarch64"];

/// Wire-format version of `latest.json` this client understands. Adding a
/// field does not bump it; a bump means a field changed meaning, and the client
/// then refuses the manifest.
const MANIFEST_SCHEMA: u32 = 1;

/// Default for a manifest written before the schema field existed.
fn default_manifest_schema() -> u32 {
    MANIFEST_SCHEMA
}

/// Manifest platform key for the running build.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub const PLATFORM: &str = "windows-x86_64";
/// Manifest platform key for the running build.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const PLATFORM: &str = "linux-x86_64";
/// Manifest platform key for the running build.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const PLATFORM: &str = "macos-aarch64";
/// Manifest platform key for a target the release does not package.
#[cfg(not(any(
    all(target_os = "windows", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64"),
)))]
pub const PLATFORM: &str = "unsupported";

const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
/// Hard ceiling for a downloaded installer (corrupt-manifest guard).
const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;

/// Errors surfaced by update checking, downloading, or verification.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// Network or HTTP-status failure.
    #[error("update check failed: {0}")]
    Http(String),
    /// The manifest or artifact signature did not verify against the pinned key.
    #[error("update signature verification failed")]
    BadSignature,
    /// The downloaded artifact hash does not match the signed manifest.
    #[error("update artifact hash mismatch")]
    BadHash,
    /// The manifest could not be parsed or carries an invalid version.
    #[error("malformed update manifest: {0}")]
    BadManifest(String),
    #[error("no update artifact published for {PLATFORM}")]
    NoPlatformAsset,
    #[error("update download I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The installer directory is not private to this account.
    #[error("refusing to download an installer into a shared directory: {0}")]
    UnsafeDownloadDir(String),
    /// No installer handoff on this platform.
    #[error("in-app install is not supported on this platform")]
    Unsupported,
    /// macOS handoff accepts only a `.pkg`.
    #[error("macOS update artifact must be a .pkg installer")]
    UnsupportedInstallerFormat,
}

#[derive(serde::Deserialize)]
struct Manifest {
    /// Absent in manifests written before the field existed.
    #[serde(default = "default_manifest_schema")]
    schema: u32,
    version: String,
    #[serde(default)]
    notes: Option<String>,
    platforms: BTreeMap<String, PlatformArtifact>,
}

/// A newer release the operator can choose to install.
#[derive(Clone, Debug)]
pub struct AvailableUpdate {
    pub version: semver::Version,
    pub notes: Option<String>,
    /// `None` when the release has no artifact for [`PLATFORM`]; the update is
    /// still announced but cannot be installed in-app.
    artifact: Option<PlatformArtifact>,
}

#[derive(serde::Deserialize, Clone, Debug)]
struct PlatformArtifact {
    url: String,
    /// Detached minisign signature of the artifact (full `.minisig` contents).
    signature: String,
    /// Lowercase hex SHA-256 of the artifact.
    sha256: String,
}

impl AvailableUpdate {
    /// Whether the release publishes a signed installer for this platform.
    #[must_use]
    pub fn downloadable(&self) -> bool {
        self.artifact.is_some()
    }

    /// Direct download URL of the installer artifact, when one exists.
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        self.artifact.as_ref().map(|artifact| artifact.url.as_str())
    }
}

#[cfg(test)]
mod tests;
