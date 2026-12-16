//! Disk queue for single-instance handoff: request files polled into the listener channel.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use eframe::egui;

use crate::desktop::app_paths::app_state_dir;

use super::protocol::{
    CAPABILITY_ACK, CAPABILITY_PROBE, MAX_REQUEST_BYTES, OPEN_REQUEST_ACK, is_capability_probe,
    is_fallback_ack, is_native_request, parse_request, serialize_fallback_ack, serialize_request,
};
use super::{FALLBACK_POLL_INTERVAL, OpenRequest};

const NATIVE_ACK_TIMEOUT: Duration = Duration::from_secs(2);

const NATIVE_ACK_POLL_INTERVAL: Duration = Duration::from_millis(25);

const ORPHAN_FILE_MAX_AGE: Duration = Duration::from_secs(120);

const MAX_ORPHAN_FILES_SCANNED_PER_POLL: usize = 32;

static NEXT_REQUEST_NONCE: AtomicU64 = AtomicU64::new(0);

static NEXT_ORPHAN_SCAN_START: AtomicU64 = AtomicU64::new(0);

/// Result of a disk-queue native-path handoff.
pub(super) enum NativeDiskOutcome {
    /// The running copy acknowledged the request.
    Accepted,
    /// No running copy acknowledged the capability probe.
    Unsupported,
    /// The request was published but not acknowledged; it may already be queued.
    Unconfirmed,
}

/// Queue an open request in the disk request directory.
pub(super) fn write_disk_open_request(request: &OpenRequest) -> Result<()> {
    let dir = open_request_dir().context("locating open request directory")?;
    let payload = serialize_request(request)?;
    publish_new_open_request_in(&dir, &payload)
}

/// Queue a Finder document-open callback.
#[cfg(target_os = "macos")]
pub(super) fn write_macos_open_request(request: &OpenRequest) -> Result<()> {
    let payload = serialize_request(request).context("encoding a Finder document-open request")?;
    let dir = open_request_dir().context("locating the single-instance request queue")?;
    publish_new_open_request_in(&dir, &payload)
}

fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        builder.mode(0o700);
    }
    builder.create(dir)?;
    #[cfg(unix)]
    {
        let metadata = std::fs::symlink_metadata(dir)?;
        if !metadata.file_type().is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "single-instance queue directory is not a directory",
            ));
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)
}

fn publish_new_open_request_in(dir: &Path, payload: &[u8]) -> Result<()> {
    ensure_private_dir(dir).context("creating the open request directory")?;
    let request_path = dir.join(unique_request_file_name());
    publish_request_file(&request_path, payload, write_private_file)
}

/// Probe the disk listener, binding each ack to the request nonce.
pub(super) fn write_native_disk_open_request(payload: &[u8]) -> Result<NativeDiskOutcome> {
    let dir = open_request_dir().context("locating the single-instance request queue")?;
    ensure_private_dir(&dir).context("creating the single-instance request queue")?;
    let nonce = unique_request_id();
    let probe_path = dir.join(format!("{nonce}.probe"));
    let ack_path = dir.join(format!("{nonce}.ack"));

    publish_atomically(&probe_path, &CAPABILITY_PROBE)
        .context("publishing a path-free single-instance capability probe")?;
    if !wait_for_native_ack(&ack_path, CAPABILITY_ACK, &nonce) {
        // Best-effort cleanup of the probe and ack files.
        let _ = std::fs::remove_file(&probe_path);
        // Best-effort cleanup of the probe ack file.
        let _ = std::fs::remove_file(&ack_path);
        return Ok(NativeDiskOutcome::Unsupported);
    }
    // Best-effort cleanup of the probe file after the capability check.
    let _ = std::fs::remove_file(&probe_path);

    let request_path = dir.join(format!("{nonce}.open"));
    if let Err(error) = publish_atomically(&request_path, payload) {
        // Best-effort cleanup of the request and ack files after publish failed.
        let _ = std::fs::remove_file(&request_path);
        // Best-effort cleanup of the request ack file.
        let _ = std::fs::remove_file(&ack_path);
        return Err(error).context("publishing the native single-instance request");
    }
    if wait_for_native_ack(&ack_path, OPEN_REQUEST_ACK, &nonce) {
        Ok(NativeDiskOutcome::Accepted)
    } else {
        // Best-effort cleanup of the unconfirmed request and ack files.
        let _ = std::fs::remove_file(&request_path);
        // Best-effort cleanup of the unconfirmed ack file.
        let _ = std::fs::remove_file(&ack_path);
        Ok(NativeDiskOutcome::Unconfirmed)
    }
}

fn publish_atomically(path: &Path, payload: &[u8]) -> Result<()> {
    publish_file(
        path,
        payload,
        write_private_file,
        "writing a single-instance queue file",
        "publishing a single-instance queue file",
    )
}

fn wait_for_native_ack(path: &Path, kind: [u8; 8], nonce: &str) -> bool {
    let deadline = Instant::now() + NATIVE_ACK_TIMEOUT;
    let max_ack_bytes = CAPABILITY_ACK.len().saturating_add(nonce.len());
    loop {
        if let Ok(bytes) = read_bounded_file(path, max_ack_bytes) {
            let accepted = is_fallback_ack(&bytes, kind, nonce);
            // Best-effort cleanup of the consumed ack file.
            let _ = std::fs::remove_file(path);
            return accepted;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(NATIVE_ACK_POLL_INTERVAL);
    }
}

fn read_bounded_file(path: &Path, max_bytes: usize) -> io::Result<Vec<u8>> {
    let read_limit = u64::try_from(max_bytes.saturating_add(1)).unwrap_or(u64::MAX);
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(read_limit).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "single-instance queue file exceeds its size limit",
        ));
    }
    Ok(bytes)
}

fn publish_request_file(
    request_path: &Path,
    payload: &[u8],
    write_payload: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
) -> Result<()> {
    publish_file(
        request_path,
        payload,
        write_payload,
        "writing an open request",
        "publishing an open request",
    )
}

fn publish_file(
    path: &Path,
    payload: &[u8],
    write_payload: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    write_context: &'static str,
    publish_context: &'static str,
) -> Result<()> {
    let partial_path = path.with_extension("partial");
    if let Err(error) = write_payload(&partial_path, payload) {
        // Best-effort cleanup of the partial file after the write failed.
        let _ = std::fs::remove_file(&partial_path);
        return Err(error).context(write_context);
    }
    if let Err(error) = std::fs::rename(&partial_path, path) {
        // Best-effort cleanup of the partial file after the rename failed.
        let _ = std::fs::remove_file(&partial_path);
        return Err(error).context(publish_context);
    }
    Ok(())
}

/// Poll the private request queue into `sender` until the last strong owner of
/// `listener_alive` is dropped.
pub(super) fn spawn_disk_fallback_listener(
    sender: mpsc::Sender<OpenRequest>,
    repaint_ctx: egui::Context,
    listener_alive: std::sync::Weak<()>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        loop {
            let mut delivered = false;
            if let Some(dir) = open_request_dir() {
                process_native_probes_in(&dir);
                for queued in take_open_requests_in(&dir) {
                    if sender.send(queued.request).is_err() {
                        return;
                    }
                    delivered = true;
                    if let Some(native_delivery) = queued.native_delivery
                        && let Err(error) = finish_native_delivery(&native_delivery)
                    {
                        tracing::warn!(
                            ?error,
                            "single-instance native request acknowledgement failed"
                        );
                    }
                }
                cleanup_orphaned_native_files(&dir);
            }
            if delivered {
                super::request_open_handoff_repaint(&repaint_ctx);
            }
            // An idle receiver never reports a failed send, so watch the weak handle.
            if listener_alive.upgrade().is_none() {
                return;
            }
            thread::sleep(FALLBACK_POLL_INTERVAL);
        }
    })
}

struct NativeDiskDelivery {
    processing_path: PathBuf,
    ack_path: PathBuf,
    nonce: String,
}

struct QueuedOpenRequest {
    request: OpenRequest,
    native_delivery: Option<NativeDiskDelivery>,
}

fn take_open_requests_in(dir: &Path) -> Vec<QueuedOpenRequest> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("open"))
        .collect::<Vec<_>>();
    files.sort();

    let mut requests = Vec::new();
    for path in files {
        // Log the file name only; the directory is private.
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("<unnamed>")
            .to_owned();
        match read_bounded_file(&path, MAX_REQUEST_BYTES) {
            Ok(bytes) => match parse_request(&bytes) {
                Ok(request) if !request.paths.is_empty() => {
                    if is_native_request(&bytes) {
                        let Some(nonce) = valid_request_nonce_from_path(&path) else {
                            // Best-effort cleanup of a malformed native request file.
                            let _ = std::fs::remove_file(&path);
                            continue;
                        };
                        let processing_path = path.with_extension("processing");
                        if let Err(error) = std::fs::rename(&path, &processing_path) {
                            tracing::warn!(?error, request = %name, "single-instance native request claim failed");
                            continue;
                        }
                        let ack_path = path.with_extension("ack");
                        requests.push(QueuedOpenRequest {
                            request,
                            native_delivery: Some(NativeDiskDelivery {
                                processing_path,
                                ack_path,
                                nonce: nonce.to_owned(),
                            }),
                        });
                        continue;
                    }
                    requests.push(QueuedOpenRequest {
                        request,
                        native_delivery: None,
                    });
                }
                Ok(_) => {}
                Err(error) => tracing::warn!(?error, request = %name, "open request parse failed"),
            },
            Err(error) => {
                tracing::warn!(?error, request = %name, "open request read failed");
            }
        }
        if let Err(error) = std::fs::remove_file(&path) {
            tracing::warn!(?error, request = %name, "open request cleanup failed");
        }
    }
    requests
}

fn process_native_probes_in(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("probe") {
            continue;
        }
        let Some(nonce) = valid_request_nonce_from_path(&path) else {
            // Best-effort cleanup of a malformed capability probe file.
            let _ = std::fs::remove_file(&path);
            continue;
        };
        match read_bounded_file(&path, CAPABILITY_PROBE.len()) {
            Ok(bytes) if is_capability_probe(&bytes) => {
                let ack_path = path.with_extension("ack");
                let ack = serialize_fallback_ack(CAPABILITY_ACK, nonce);
                if publish_atomically(&ack_path, &ack).is_ok() {
                    // Ack before deleting the probe so the sender can tell the peer is live.
                    // Best-effort cleanup of the consumed probe file.
                    let _ = std::fs::remove_file(path);
                }
            }
            Ok(_) => {
                // Best-effort cleanup of a probe with unexpected contents.
                let _ = std::fs::remove_file(path);
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                // Best-effort cleanup of an oversized capability probe.
                let _ = std::fs::remove_file(path);
            }
            Err(_) => {}
        }
    }
}

fn finish_native_delivery(delivery: &NativeDiskDelivery) -> Result<()> {
    let ack = serialize_fallback_ack(OPEN_REQUEST_ACK, &delivery.nonce);
    publish_atomically(&delivery.ack_path, &ack)
        .context("publishing a queued native request acknowledgement")?;
    // The request remains claimed until the acknowledgement is visible.
    std::fs::remove_file(&delivery.processing_path)
        .context("removing an acknowledged native request")
}

fn valid_request_nonce(nonce: &str) -> bool {
    !nonce.is_empty()
        && nonce.len() <= 64
        && nonce
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn valid_request_nonce_from_path(path: &Path) -> Option<&str> {
    let nonce = path.file_stem()?.to_str()?;
    valid_request_nonce(nonce).then_some(nonce)
}

fn cleanup_orphaned_native_files(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries = entries
        .filter_map(std::result::Result::ok)
        .collect::<Vec<_>>();
    entries.sort_by_key(std::fs::DirEntry::path);
    if entries.is_empty() {
        return;
    }
    let start = usize::try_from(
        NEXT_ORPHAN_SCAN_START
            .fetch_add(MAX_ORPHAN_FILES_SCANNED_PER_POLL as u64, Ordering::Relaxed),
    )
    .unwrap_or(usize::MAX)
        % entries.len();
    let scan_count = entries.len().min(MAX_ORPHAN_FILES_SCANNED_PER_POLL);
    let now = SystemTime::now();
    for offset in 0..scan_count {
        let entry = &entries[(start + offset) % entries.len()];
        let path = entry.path();
        if !matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("ack" | "probe" | "processing" | "partial")
        ) || !entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age >= ORPHAN_FILE_MAX_AGE);
        if stale {
            // Best-effort cleanup of a stale orphan queue file.
            let _ = std::fs::remove_file(path);
        }
    }
}

fn open_request_dir() -> Option<PathBuf> {
    app_state_dir().map(|base| base.join(super::OPEN_REQUEST_DIR))
}

fn unique_request_file_name() -> String {
    format!("{}.open", unique_request_id())
}

fn unique_request_id() -> String {
    let pid = std::process::id();
    let counter = NEXT_REQUEST_NONCE.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("{nanos}-{pid}-{counter}")
}

#[cfg(test)]
mod tests;
