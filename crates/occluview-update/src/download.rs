//! Manifest fetch, signature checks, and verified artifact download.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::signature::verify_signature;
use super::{
    ARTIFACT_TIMEOUT, AvailableUpdate, MANIFEST_SCHEMA, MANIFEST_SIG_URL, MANIFEST_URL,
    MAX_ARTIFACT_BYTES, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, METADATA_TIMEOUT, Manifest,
    PLATFORM, PlatformArtifact, UPDATE_PUBKEYS, UpdateError,
};

/// Fetch and verify the manifest; `Ok(None)` when current or newer.
///
/// # Errors
/// [`UpdateError`] when fetch, signature, schema or version check fails.
pub fn check_for_update(current_version: &str) -> Result<Option<AvailableUpdate>, UpdateError> {
    check_with(
        MANIFEST_URL,
        MANIFEST_SIG_URL,
        UPDATE_PUBKEYS,
        current_version,
    )
}

/// Fetch and verify a manifest from explicit URLs and keys.
///
/// # Errors
/// Same as [`check_for_update`].
pub fn check_with(
    manifest_url: &str,
    manifest_sig_url: &str,
    pubkeys: &[&str],
    current_version: &str,
) -> Result<Option<AvailableUpdate>, UpdateError> {
    check_with_agent(
        &metadata_agent(),
        manifest_url,
        manifest_sig_url,
        pubkeys,
        current_version,
    )
}

fn check_with_agent(
    agent: &ureq::Agent,
    manifest_url: &str,
    manifest_sig_url: &str,
    pubkeys: &[&str],
    current_version: &str,
) -> Result<Option<AvailableUpdate>, UpdateError> {
    let manifest_bytes = fetch_bytes(agent, manifest_url, MAX_MANIFEST_BYTES)?;
    let signature = fetch_bytes(agent, manifest_sig_url, MAX_SIGNATURE_BYTES)?;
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

/// Download and verify the installer into `dest_dir` with [`UPDATE_PUBKEYS`].
///
/// # Errors
/// See [`download_with`].
pub fn download_update(
    update: &AvailableUpdate,
    dest_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, UpdateError> {
    download_with(update, UPDATE_PUBKEYS, dest_dir, progress)
}

/// Download and verify the installer with explicit keys; `progress` gets
/// `(downloaded, announced_total)`.
///
/// # Errors
/// Missing asset, unsafe directory, bad name, HTTP, oversized body, IO, hash or signature.
pub fn download_with(
    update: &AvailableUpdate,
    pubkeys: &[&str],
    dest_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, UpdateError> {
    download_with_agent(&artifact_agent(), update, pubkeys, dest_dir, progress)
}

fn download_with_agent(
    agent: &ureq::Agent,
    update: &AvailableUpdate,
    pubkeys: &[&str],
    dest_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, UpdateError> {
    let artifact = update
        .artifact
        .as_ref()
        .ok_or(UpdateError::NoPlatformAsset)?;

    let file_name = artifact_file_name(&artifact.url)
        .ok_or_else(|| UpdateError::BadManifest("artifact URL has no file name".to_string()))?;
    prepare_download_dir(dest_dir)?;
    let response = call_get(agent, &artifact.url)?;

    let final_path = dest_dir.join(file_name);
    let temp_path = dest_dir.join(format!("{file_name}.partial"));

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
            remove_best_effort(&temp_path);
            Err(error)
        }
    }
}

fn remove_best_effort(path: &Path) {
    if let Err(error) = std::fs::remove_file(path) {
        tracing::debug!(%error, path = %path.display(), "best-effort download cleanup failed");
    }
}

pub(super) struct ArtifactVerification<'a> {
    pub(super) artifact: &'a PlatformArtifact,
    pub(super) pubkeys: &'a [&'a str],
    pub(super) max_bytes: u64,
}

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
    // Surface delayed write errors before the read-back.
    std::io::Write::flush(&mut file)?;
    file.sync_all()?;
    drop(file);

    let digest = hasher.finalize();
    let actual = lower_hex(&digest);
    if actual != artifact.sha256 {
        return Err(UpdateError::BadHash);
    }
    let payload = read_artifact(temp_path, max_bytes)?;
    verify_signature(pubkeys, &payload, artifact.signature.as_bytes())
}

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

pub(super) fn artifact_file_name(url: &str) -> Option<&str> {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let path = match path.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?.1,
        None => path,
    };
    path.rsplit('/').next().filter(|name| {
        !name.is_empty() && *name != "." && *name != ".." && !name.contains(['\\', ':'])
    })
}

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
    agent_with_policy(timeout, true)
}

fn agent_with_policy(timeout: Duration, https_only: bool) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .timeout_resolve(Some(METADATA_TIMEOUT))
        .timeout_connect(Some(METADATA_TIMEOUT))
        .timeout_recv_response(Some(METADATA_TIMEOUT))
        .max_redirects(5)
        .https_only(https_only)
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

#[cfg(test)]
pub(super) fn plain_http_metadata_agent() -> ureq::Agent {
    plain_http_agent_with_timeout(METADATA_TIMEOUT)
}

#[cfg(test)]
fn plain_http_artifact_agent() -> ureq::Agent {
    plain_http_agent_with_timeout(ARTIFACT_TIMEOUT)
}

#[cfg(test)]
fn plain_http_agent_with_timeout(timeout: Duration) -> ureq::Agent {
    agent_with_policy(timeout, false)
}

#[cfg(test)]
pub(super) fn check_with_plain_http(
    manifest_url: &str,
    manifest_sig_url: &str,
    pubkeys: &[&str],
    current_version: &str,
) -> Result<Option<AvailableUpdate>, UpdateError> {
    check_with_agent(
        &plain_http_metadata_agent(),
        manifest_url,
        manifest_sig_url,
        pubkeys,
        current_version,
    )
}

#[cfg(test)]
pub(super) fn download_with_plain_http(
    update: &AvailableUpdate,
    pubkeys: &[&str],
    dest_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, UpdateError> {
    download_with_agent(
        &plain_http_artifact_agent(),
        update,
        pubkeys,
        dest_dir,
        progress,
    )
}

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

pub(super) fn parse_version(raw: &str) -> Result<semver::Version, UpdateError> {
    let trimmed = raw.trim();
    semver::Version::parse(trimmed.strip_prefix('v').unwrap_or(trimmed))
        .map_err(|error| UpdateError::BadManifest(format!("bad version {raw:?}: {error}")))
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    lower_hex(&Sha256::digest(bytes))
}

fn lower_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        if write!(text, "{byte:02x}").is_err() {
            return text;
        }
    }
    text
}
