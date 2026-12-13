//! Signed, offer-only update checks: verify the release manifest and its minisign
//! signature, compare versions, then verify the installer before handoff.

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

/// Location of the signed `latest.json` release manifest.
pub const MANIFEST_URL: &str =
    "https://github.com/occlutrace/OccluView/releases/latest/download/latest.json";
/// Detached minisign signature for [`MANIFEST_URL`].
pub const MANIFEST_SIG_URL: &str =
    "https://github.com/occlutrace/OccluView/releases/latest/download/latest.json.minisig";
/// Minisign public key that signs release manifests.
pub const UPDATE_PUBKEY: &str = "RWRoIIL40qxwrFOI5OeCx0Fcf1ClUksy36PrIZrdKkGhQq2kFOtITQnq";

/// Every key an installed copy accepts; the list permits staged key rotation.
pub const UPDATE_PUBKEYS: &[&str] = &[UPDATE_PUBKEY];

/// Platform keys the release workflow publishes; must match `scripts/write-latest-json.py`.
pub const PUBLISHED_PLATFORMS: &[&str] = &["windows-x86_64", "linux-x86_64", "macos-aarch64"];

/// Wire-format version of `latest.json`; a field changing meaning bumps it.
const MANIFEST_SCHEMA: u32 = 1;

fn default_manifest_schema() -> u32 {
    MANIFEST_SCHEMA
}

/// Manifest platform key for the running build.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub const PLATFORM: &str = "windows-x86_64";
/// Manifest platform key for a Linux x86_64 build.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const PLATFORM: &str = "linux-x86_64";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const PLATFORM: &str = "macos-aarch64";
#[cfg(not(any(
    all(target_os = "windows", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64"),
)))]
pub const PLATFORM: &str = "unsupported";

const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;

/// Failures raised while checking, downloading, or verifying an update.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// Transport or HTTP status failure, with its detail message.
    #[error("update check failed: {0}")]
    Http(String),
    /// Manifest or installer signature did not verify against the trusted keys.
    #[error("update signature verification failed")]
    BadSignature,
    /// Downloaded artifact does not match the SHA-256 in the manifest.
    #[error("update artifact hash mismatch")]
    BadHash,
    /// Manifest is missing required fields or cannot be parsed; holds the reason.
    #[error("malformed update manifest: {0}")]
    BadManifest(String),
    /// Release publishes no artifact for [`PLATFORM`].
    #[error("no update artifact published for {PLATFORM}")]
    NoPlatformAsset,
    /// Reading or writing download files failed.
    #[error("update download I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Download directory is shared with other users; holds the offending path.
    #[error("refusing to download an installer into a shared directory: {0}")]
    UnsafeDownloadDir(String),
    /// In-app install is not available on this platform.
    #[error("in-app install is not supported on this platform")]
    Unsupported,
    /// macOS artifact is not a `.pkg` installer.
    #[error("macOS update artifact must be a .pkg installer")]
    UnsupportedInstallerFormat,
}

#[derive(serde::Deserialize)]
struct Manifest {
    #[serde(default = "default_manifest_schema")]
    schema: u32,
    version: String,
    #[serde(default)]
    notes: Option<String>,
    platforms: BTreeMap<String, PlatformArtifact>,
}

/// An update newer than the running build, as published in the manifest.
#[derive(Clone, Debug)]
pub struct AvailableUpdate {
    /// Version of the available release.
    pub version: semver::Version,
    /// Release notes text, when the manifest carries one.
    pub notes: Option<String>,
    /// `None` when the release has no artifact for [`PLATFORM`].
    artifact: Option<PlatformArtifact>,
}

#[derive(serde::Deserialize, Clone, Debug)]
struct PlatformArtifact {
    url: String,
    signature: String,
    sha256: String,
}

impl AvailableUpdate {
    /// Report whether an installer artifact exists for this platform.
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
