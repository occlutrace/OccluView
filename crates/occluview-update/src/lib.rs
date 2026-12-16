//! Signed, offer-only update checks: fetches and verifies `latest.json`, never installs unasked.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        reason = "unit tests unwrap fixtures and signed payloads"
    )
)]

mod download;
mod install;
mod signature;

use std::collections::BTreeMap;
use std::time::Duration;

pub use download::{check_for_update, check_with, download_update, download_with};
pub use install::{verify_and_launch_installer, verify_installer, verify_installer_with};

/// Location of the signed `latest.json` release manifest.
pub const MANIFEST_URL: &str =
    "https://github.com/occlutrace/OccluView/releases/latest/download/latest.json";

/// Detached minisign signature for [`MANIFEST_URL`].
pub const MANIFEST_SIG_URL: &str =
    "https://github.com/occlutrace/OccluView/releases/latest/download/latest.json.minisig";

/// Minisign public key for release manifests and installer artifacts.
pub const UPDATE_PUBKEY: &str = "RWRoIIL40qxwrFOI5OeCx0Fcf1ClUksy36PrIZrdKkGhQq2kFOtITQnq";

/// Keys this build accepts.
pub const UPDATE_PUBKEYS: &[&str] = &[UPDATE_PUBKEY];

/// Platform keys a release can carry.
pub const PUBLISHED_PLATFORMS: &[&str] = &["windows-x86_64", "linux-x86_64", "macos-aarch64"];

/// Untrusted-input entry points used by the standalone fuzz crate.
#[cfg(feature = "fuzz")]
pub mod fuzz {
    /// Parse a release manifest from untrusted JSON bytes.
    pub fn manifest(bytes: &[u8]) {
        drop(serde_json::from_slice::<super::Manifest>(bytes));
    }

    /// Verify a minisign signature over untrusted message bytes.
    pub fn signature(pubkeys: &[&str], message: &[u8], signature: &[u8]) {
        drop(super::signature::verify_signature(
            pubkeys, message, signature,
        ));
    }
}

const MANIFEST_SCHEMA: u32 = 1;

fn default_manifest_schema() -> u32 {
    MANIFEST_SCHEMA
}

/// Manifest platform key for the running build.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub const PLATFORM: &str = "windows-x86_64";

/// Manifest platform key for a Linux `x86_64` build.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const PLATFORM: &str = "linux-x86_64";

/// Manifest platform key for a macOS aarch64 build.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const PLATFORM: &str = "macos-aarch64";

/// Manifest platform key for a build with no published artifact.
#[cfg(not(any(
    all(target_os = "windows", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64"),
)))]
pub const PLATFORM: &str = "unsupported";

const METADATA_TIMEOUT: Duration = Duration::from_secs(20);

const ARTIFACT_TIMEOUT: Duration = Duration::from_mins(30);

const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;

const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

const MAX_SIGNATURE_BYTES: u64 = 64 * 1024;

/// Failures from checking, downloading, verifying, or launching an update.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// Transport, HTTP status, or size-limit failure, with its message.
    #[error("update check failed: {0}")]
    Http(String),
    /// Manifest or installer signature did not verify against the trusted keys.
    #[error("update signature verification failed")]
    BadSignature,
    /// Downloaded artifact does not match the SHA-256 in the manifest.
    #[error("update artifact hash mismatch")]
    BadHash,
    /// Installer exceeds the size limit, on disk or during download.
    #[error("update installer exceeds the size limit")]
    ArtifactTooLarge,
    /// Manifest content, a version string, or an artifact URL is invalid or unsupported.
    #[error("malformed update manifest: {0}")]
    BadManifest(String),
    /// Release publishes no artifact for [`PLATFORM`].
    #[error("no update artifact published for {PLATFORM}")]
    NoPlatformAsset,
    /// File access, artifact body read, or process spawn failed.
    #[error("update download I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Download directory was refused.
    #[error("refusing to download an installer into a shared directory: {0}")]
    UnsafeDownloadDir(String),
    /// In-app install is not available on this system.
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
    /// Release notes, when present.
    pub notes: Option<String>,
    artifact: Option<PlatformArtifact>,
}

#[derive(serde::Deserialize, Clone, Debug)]
struct PlatformArtifact {
    url: String,
    signature: String,
    sha256: String,
}

impl AvailableUpdate {
    /// Whether an installer artifact exists for this platform.
    #[must_use]
    pub fn downloadable(&self) -> bool {
        self.artifact.is_some()
    }

    /// Download URL of the installer, when one exists.
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        self.artifact.as_ref().map(|artifact| artifact.url.as_str())
    }
}

#[cfg(test)]
mod tests;
