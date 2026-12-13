//! Manifest fetch, signature checks, and verified artifact download.
//!
//! The client fetches `latest.json` and its detached signature over an
//! HTTPS-only agent, verifies the signature before parsing, and compares
//! versions. A download is written beside its destination and renamed only
//! after its SHA-256 and signature match the signed manifest.

use std::io::Read;
use std::path::{Path, PathBuf};

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

use super::{
    AvailableUpdate, Manifest, PlatformArtifact, UpdateError, HTTP_TIMEOUT, MANIFEST_SCHEMA,
    MANIFEST_SIG_URL, MANIFEST_URL, MAX_ARTIFACT_BYTES, PLATFORM, UPDATE_PUBKEYS,
};

/// Fetch and verify the manifest; report a newer version when one exists.
///
/// Returns `Ok(None)` when the running version is current (or newer).
///
/// # Errors
/// Any network, signature, or manifest-shape failure. Callers treat errors as
/// "no update today" and stay quiet. Never block the app on this.
pub fn check_for_update(current_version: &str) -> Result<Option<AvailableUpdate>, UpdateError> {
    check_with(
        MANIFEST_URL,
        MANIFEST_SIG_URL,
        UPDATE_PUBKEYS,
        current_version,
    )
}

/// [`check_for_update`] with injectable endpoints (tests).
///
/// # Errors
/// See [`check_for_update`].
pub fn check_with(
    manifest_url: &str,
    manifest_sig_url: &str,
    pubkeys: &[&str],
    current_version: &str,
) -> Result<Option<AvailableUpdate>, UpdateError> {
    let agent = agent();
    let manifest_bytes = fetch_bytes(&agent, manifest_url, 1024 * 1024)?;
    let signature = fetch_bytes(&agent, manifest_sig_url, 64 * 1024)?;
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
    // A missing platform entry is not an error: the newer release is still
    // announced so the operator can fetch it manually from the release page.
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

/// Download the installer into `dest_dir`, verifying the SHA-256 from the
/// signed manifest and the artifact's own minisign signature before returning
/// the final path. A failed verification removes the temp file.
///
/// `progress` receives `(bytes_downloaded, total_bytes_if_known)`.
///
/// # Errors
/// Network, I/O, hash, or signature failures.
pub fn download_update(
    update: &AvailableUpdate,
    dest_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, UpdateError> {
    download_with(update, UPDATE_PUBKEYS, dest_dir, progress)
}

/// [`download_update`] with an injectable public key (tests).
///
/// # Errors
/// See [`download_update`].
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
    let agent = agent();
    let response = call_get(&agent, &artifact.url)?;

    // The artifact name is attacker-shaped even after the signature check:
    // a manifest publisher chooses it. Accept only the last URL segment, and
    // only a plain name: no separators or colons, and not `.` or `..`, which
    // would resolve to the destination directory itself.
    let file_name = artifact
        .url
        .rsplit('/')
        .next()
        .filter(|name| {
            !name.is_empty() && *name != "." && *name != ".." && !name.contains(['\\', ':'])
        })
        .ok_or_else(|| UpdateError::BadManifest("artifact URL has no file name".to_string()))?;
    prepare_download_dir(dest_dir)?;
    let final_path = dest_dir.join(file_name);
    let temp_path = dest_dir.join(format!("{file_name}.partial"));

    // Any failure past this point (dropped connection, full disk, hash or
    // signature mismatch, failed rename) must not leave a half-written
    // `.partial` behind: a stale partial looks like a resumable download and
    // would never be retried cleanly.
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

/// Inputs for one streamed download verification.
pub(super) struct ArtifactVerification<'a> {
    pub(super) artifact: &'a PlatformArtifact,
    pub(super) pubkeys: &'a [&'a str],
    pub(super) max_bytes: u64,
}

/// Stream the response body into `temp_path`, verifying its SHA-256 and its
/// detached minisign signature against the signed manifest. Leaves the fully
/// written temp file in place on success; the caller renames it and removes it
/// on error.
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
            return Err(UpdateError::Http(format!(
                "update artifact exceeds the {max_bytes}-byte download limit"
            )));
        }
        std::io::Write::write_all(&mut file, &buffer[..read])?;
        hasher.update(&buffer[..read]);
        downloaded += read as u64;
        progress(downloaded, total);
    }
    // Flush + sync so a write the OS buffered is on disk before the hash is
    // trusted: a full disk surfaces here, not silently.
    std::io::Write::flush(&mut file)?;
    file.sync_all()?;
    drop(file);

    let digest = hasher.finalize();
    let mut actual = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(actual, "{byte:02x}");
    }
    if actual != artifact.sha256 {
        return Err(UpdateError::BadHash);
    }
    let payload = std::fs::read(temp_path)?;
    verify_signature(pubkeys, &payload, artifact.signature.as_bytes())
}

/// Create the download directory. On Unix, refuse a symlink, a non-directory,
/// or a directory another account can write to.
///
/// The verified installer waits here from the signature check until the
/// operator clicks Install, so an account that can write here can swap the
/// verified file for one the elevated installer runs.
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
        // Windows: the caller places this under the per-user profile, whose ACL
        // already excludes other accounts.
        std::fs::create_dir_all(dest_dir).map_err(UpdateError::Io)
    }
}

pub(super) fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .max_redirects(5)
        // Only HTTPS, including redirect hops. Artifacts are signature-checked,
        // so this is not what keeps a bad one out; it keeps SECURITY.md's promise
        // of two ordinary HTTPS GETs even when a manifest carries an http URL.
        // Relaxed only for tests, whose loopback fixture server has no certificate.
        .https_only(!cfg!(test))
        .user_agent(concat!("occluview-update/", env!("CARGO_PKG_VERSION")))
        .build();
    ureq::Agent::new_with_config(config)
}

fn call_get(
    agent: &ureq::Agent,
    url: &str,
) -> Result<ureq::http::Response<ureq::Body>, UpdateError> {
    let response = match agent.get(url).call() {
        Err(error) if connection_failed(&error) => agent.get(url).call(),
        result => result,
    };
    response.map_err(|error| UpdateError::Http(error.to_string()))
}

fn connection_failed(error: &ureq::Error) -> bool {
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

/// Accept the signature if any trusted key verifies it.
///
/// Trying each key rather than picking one by id keeps the caller free of key
/// bookkeeping, and the cost is a handful of Ed25519 verifications on a
/// kilobyte manifest.
pub(super) fn verify_signature(
    pubkeys: &[&str],
    message: &[u8],
    signature: &[u8],
) -> Result<(), UpdateError> {
    let signature_text = std::str::from_utf8(signature).map_err(|_| UpdateError::BadSignature)?;
    let signature =
        Signature::decode(signature_text.trim()).map_err(|_| UpdateError::BadSignature)?;
    for pubkey in pubkeys {
        let Ok(key) = PublicKey::from_base64(pubkey) else {
            continue;
        };
        if key.verify(message, &signature, false).is_ok() {
            return Ok(());
        }
    }
    Err(UpdateError::BadSignature)
}

pub(super) fn parse_version(raw: &str) -> Result<semver::Version, UpdateError> {
    semver::Version::parse(raw.trim().trim_start_matches('v'))
        .map_err(|error| UpdateError::BadManifest(format!("bad version {raw:?}: {error}")))
}
