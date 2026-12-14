//! Manifest fetch, signature checks, and verified artifact download; the file is renamed only after verification.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::signature::verify_signature;
use super::{
    AvailableUpdate, Manifest, PlatformArtifact, UpdateError, ARTIFACT_TIMEOUT, MANIFEST_SCHEMA,
    MANIFEST_SIG_URL, MANIFEST_URL, MAX_ARTIFACT_BYTES, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES,
    METADATA_TIMEOUT, PLATFORM, UPDATE_PUBKEYS,
};

/// Fetch and verify the manifest; `Ok(None)` when current or newer.
///
/// # Errors
///
/// Returns [`UpdateError`] when the manifest cannot be fetched, fails signature
/// verification, is malformed, or a version cannot be parsed.
pub fn check_for_update(current_version: &str) -> Result<Option<AvailableUpdate>, UpdateError> {
    check_with(
        MANIFEST_URL,
        MANIFEST_SIG_URL,
        UPDATE_PUBKEYS,
        current_version,
    )
}

/// Fetch and verify a manifest from explicit URLs and keys; `Ok(None)` when
/// `current_version` is current or newer.
/// A signature is accepted when any key in `pubkeys` verifies it.
/// A manifest whose `schema` is not one this build reads is refused as
/// [`UpdateError::BadManifest`].
///
/// # Errors
///
/// Returns [`UpdateError`] when the manifest cannot be fetched, fails signature
/// verification, is malformed, or a version cannot be parsed.
pub fn check_with(
    manifest_url: &str,
    manifest_sig_url: &str,
    pubkeys: &[&str],
    current_version: &str,
) -> Result<Option<AvailableUpdate>, UpdateError> {
    let agent = metadata_agent();
    let manifest_bytes = fetch_bytes(&agent, manifest_url, MAX_MANIFEST_BYTES)?;
    let signature = fetch_bytes(&agent, manifest_sig_url, MAX_SIGNATURE_BYTES)?;
    verify_signature(pubkeys, &manifest_bytes, &signature)?;

    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| UpdateError::BadManifest(error.to_string()))?;
    if !(1..=MANIFEST_SCHEMA).contains(&manifest.schema) {
        return Err(UpdateError::BadManifest(format!(
            "manifest schema {} is not supported; this client reads schema {MANIFEST_SCHEMA}",
            manifest.schema
        )));
    }
    let latest = parse_version(&manifest.version)?;
    let current = parse_version(current_version)?;
    if !latest.cmp_precedence(&current).is_gt() {
        return Ok(None);
    }
    let artifact = manifest
        .platforms
        .get(PLATFORM)
        .map(|entry| PlatformArtifact {
            url: entry.url.clone(),
            signature: entry.signature.clone(),
            sha256: entry.sha256.to_ascii_lowercase(),
        });
    Ok(Some(AvailableUpdate {
        version: latest,
        notes: manifest.notes,
        artifact,
    }))
}

/// Download and verify the installer for `update` into `dest_dir`, using
/// [`UPDATE_PUBKEYS`].
///
/// `progress` and the returned path follow [`download_with`].
///
/// # Errors
///
/// See [`download_with`].
pub fn download_update(
    update: &AvailableUpdate,
    dest_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, UpdateError> {
    download_with(update, UPDATE_PUBKEYS, dest_dir, progress)
}

/// Download and verify the installer for `update` into `dest_dir`, using
/// explicit trusted keys; a missing `dest_dir` is created.
///
/// The returned path is `dest_dir` joined with the last segment of the signed
/// artifact URL, replacing a file of that name. `progress` receives cumulative
/// `(bytes_downloaded, total_bytes)`; `total_bytes` is the announced
/// `Content-Length`, `None` when the header is missing or unreadable, and a
/// hint that does not bound the transfer.
///
/// # Errors
///
/// [`UpdateError::NoPlatformAsset`] without an artifact for [`PLATFORM`],
/// [`UpdateError::BadManifest`] when the artifact URL has no plain file name,
/// [`UpdateError::UnsafeDownloadDir`] when `dest_dir` is a symlink, not a
/// directory, or writable by group or other (Unix only),
/// [`UpdateError::ArtifactTooLarge`] when the body exceeds the artifact size
/// limit, [`UpdateError::Http`] when the request fails, [`UpdateError::Io`]
/// when the directory or file cannot be written or the body read fails, and
/// [`UpdateError::BadHash`] or [`UpdateError::BadSignature`] when the transfer
/// does not verify.
pub fn download_with(
    update: &AvailableUpdate,
    pubkeys: &[&str],
    dest_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, UpdateError> {
    let artifact = update
        .artifact
        .as_ref()
        .ok_or(UpdateError::NoPlatformAsset)?;

    // The artifact name is untrusted: take the last URL segment, then reject `.`,
    // `..`, empty names, and the separators Windows treats as a path.
    let file_name = artifact
        .url
        .rsplit('/')
        .next()
        .filter(|name| {
            !name.is_empty() && *name != "." && *name != ".." && !name.contains(['\\', ':'])
        })
        .ok_or_else(|| UpdateError::BadManifest("artifact URL has no file name".to_string()))?;
    prepare_download_dir(dest_dir)?;
    let agent = artifact_agent();
    let response = call_get(&agent, &artifact.url)?;

    let final_path = dest_dir.join(file_name);
    let temp_path = dest_dir.join(format!("{file_name}.partial"));

    // Remove a failed `.partial`; a cleanup error is ignored because the next
    // attempt truncates the same name.
    match stream_and_verify(
        response,
        &temp_path,
        ArtifactVerification {
            artifact,
            pubkeys,
            max_bytes: MAX_ARTIFACT_BYTES,
        },
        progress,
    )
    .and_then(|()| std::fs::rename(&temp_path, &final_path).map_err(UpdateError::Io))
    {
        Ok(()) => Ok(final_path),
        Err(error) => {
            let _ = std::fs::remove_file(&temp_path);
            Err(error)
        }
    }
}

/// Artifact, trusted keys, and byte cap for one streamed download.
pub(super) struct ArtifactVerification<'a> {
    pub(super) artifact: &'a PlatformArtifact,
    pub(super) pubkeys: &'a [&'a str],
    pub(super) max_bytes: u64,
}

/// Write the body to `temp_path`, failing as soon as it exceeds `max_bytes`, then
/// check SHA-256 and the detached signature over the stored bytes. The caller
/// removes a failed `temp_path`; the signature covers the whole file, so it is
/// read back into memory.
pub(super) fn stream_and_verify(
    response: ureq::http::Response<ureq::Body>,
    temp_path: &Path,
    verification: ArtifactVerification<'_>,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<(), UpdateError> {
    let ArtifactVerification {
        artifact,
        pubkeys,
        max_bytes,
    } = verification;
    let total = response
        .headers()
        .get("Content-Length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    let mut reader = response
        .into_body()
        .into_reader()
        .take(max_bytes.saturating_add(1));
    let mut file = std::fs::File::create(temp_path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        if read as u64 > max_bytes.saturating_sub(downloaded) {
            return Err(UpdateError::ArtifactTooLarge);
        }
        std::io::Write::write_all(&mut file, &buffer[..read])?;
        hasher.update(&buffer[..read]);
        downloaded += read as u64;
        progress(downloaded, total);
    }
    // Flush and sync so a delayed write error surfaces before the file is read
    // back for signature verification.
    std::io::Write::flush(&mut file)?;
    file.sync_all()?;
    drop(file);

    let digest = hasher.finalize();
    let actual = lower_hex(&digest);
    if actual != artifact.sha256 {
        return Err(UpdateError::BadHash);
    }
    let payload = std::fs::read(temp_path)?;
    verify_signature(pubkeys, &payload, artifact.signature.as_bytes())
}

/// Read a stored artifact for verification, refusing more than `max_bytes`.
pub(super) fn read_artifact(path: &Path, max_bytes: u64) -> Result<Vec<u8>, UpdateError> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > max_bytes {
        return Err(UpdateError::ArtifactTooLarge);
    }
    let mut bytes = Vec::new();
    let mut reader = file.take(max_bytes.saturating_add(1));
    reader.read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(UpdateError::ArtifactTooLarge);
    }
    Ok(bytes)
}

/// Create a missing download directory with mode `0o700`. On Unix, refuse an
/// existing symlink, non-directory, or group- or other-writable directory; on
/// other platforms the caller must pass a directory whose ACL excludes others.
pub(super) fn prepare_download_dir(dest_dir: &Path) -> Result<(), UpdateError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

        if let Ok(existing) = std::fs::symlink_metadata(dest_dir) {
            if existing.file_type().is_symlink() {
                return Err(UpdateError::UnsafeDownloadDir(
                    "it is a symbolic link".to_string(),
                ));
            }
            if !existing.is_dir() {
                return Err(UpdateError::UnsafeDownloadDir(
                    "it is not a directory".to_string(),
                ));
            }
            let mode = existing.permissions().mode() & 0o777;
            if mode & 0o022 != 0 {
                return Err(UpdateError::UnsafeDownloadDir(format!(
                    "mode {mode:04o} lets other accounts write into it"
                )));
            }
            return Ok(());
        }
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dest_dir)
            .map_err(UpdateError::Io)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dest_dir).map_err(UpdateError::Io)
    }
}

fn agent_with_timeout(timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .timeout_resolve(Some(METADATA_TIMEOUT))
        .timeout_connect(Some(METADATA_TIMEOUT))
        .timeout_recv_response(Some(METADATA_TIMEOUT))
        .max_redirects(5)
        // HTTPS only, including redirect hops. Unit tests allow loopback HTTP; the
        // shipped build is covered by tests/plain_http_refused.rs.
        .https_only(!cfg!(test))
        .user_agent(concat!("occluview-update/", env!("CARGO_PKG_VERSION")))
        .build();
    ureq::Agent::new_with_config(config)
}

pub(super) fn metadata_agent() -> ureq::Agent {
    agent_with_timeout(METADATA_TIMEOUT)
}

pub(super) fn artifact_agent() -> ureq::Agent {
    agent_with_timeout(ARTIFACT_TIMEOUT)
}

/// GET `url`, retrying once when the connection was reset or aborted.
fn call_get(
    agent: &ureq::Agent,
    url: &str,
) -> Result<ureq::http::Response<ureq::Body>, UpdateError> {
    let response = match agent.get(url).call() {
        Err(error) if is_connection_reset(&error) => agent.get(url).call(),
        result => result,
    };
    response.map_err(|error| UpdateError::Http(error.to_string()))
}

fn is_connection_reset(error: &ureq::Error) -> bool {
    matches!(
        error,
        ureq::Error::Io(source)
            if matches!(
                source.kind(),
                std::io::ErrorKind::ConnectionAborted | std::io::ErrorKind::ConnectionReset
            )
    )
}

/// Fetch `url` and return at most `limit` bytes; a larger body is refused.
pub(super) fn fetch_bytes(
    agent: &ureq::Agent,
    url: &str,
    limit: u64,
) -> Result<Vec<u8>, UpdateError> {
    let response = call_get(agent, url)?;
    let bytes = response
        .into_body()
        .into_with_config()
        .limit(limit.saturating_add(1))
        .read_to_vec()
        .map_err(|error| UpdateError::Http(error.to_string()))?;
    if bytes.len() > usize::try_from(limit).unwrap_or(usize::MAX) {
        return Err(UpdateError::Http(format!(
            "response exceeds the {limit}-byte limit"
        )));
    }
    Ok(bytes)
}

/// Parse a version string, tolerating a leading `v` and surrounding whitespace.
pub(super) fn parse_version(raw: &str) -> Result<semver::Version, UpdateError> {
    semver::Version::parse(raw.trim().trim_start_matches('v'))
        .map_err(|error| UpdateError::BadManifest(format!("bad version {raw:?}: {error}")))
}

/// Lowercase hex SHA-256 of `bytes`.
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    lower_hex(&Sha256::digest(bytes))
}

fn lower_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}
