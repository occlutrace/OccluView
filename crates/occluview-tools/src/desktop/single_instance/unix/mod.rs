//! Unix single-instance ownership: lock file, socket listener, client and native probe.

use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use eframe::egui;

use super::protocol::{
    CAPABILITY_ACK, CAPABILITY_PROBE, MAX_REQUEST_BYTES, OPEN_REQUEST_ACK, is_capability_probe,
    is_native_request, parse_request, serialize_request,
};
use super::{OpenRequest, SingleInstance};

const SOCKET_NAME: &str = "open-requests.sock";

const LOCK_FILE_NAME: &str = "single-instance.lock";

/// Private permission mode for the socket parent directory.
const PRIVATE_DIR_MODE: u32 = 0o700;

/// Private permission mode for the socket file.
const PRIVATE_FILE_MODE: u32 = 0o600;

/// Timeout for one socket read, so a peer that sends nothing times out.
const SOCKET_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Timeout for one socket write to a peer.
const SOCKET_WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// Acquire the per-user lock file; `secondary` is true when another handle or process holds it.
pub(super) fn acquire() -> Result<SingleInstance> {
    let lock_path = lock_file_path().context("locating single-instance lock file")?;
    acquire_lock_file(lock_path)
}

/// Serve socket open requests on a background thread; a failed bind exits, and
/// the loop ends when a request cannot be sent to the channel receiver.
pub(super) fn spawn_socket_listener(sender: mpsc::Sender<OpenRequest>, repaint_ctx: egui::Context) {
    thread::spawn(move || run_socket_listener(sender, repaint_ctx));
}

fn run_socket_listener(sender: mpsc::Sender<OpenRequest>, repaint_ctx: egui::Context) {
    let listener = match bind_socket_listener() {
        Ok(listener) => listener,
        Err(error) => {
            tracing::warn!(?error, "single-instance socket listener unavailable");
            return;
        }
    };
    for stream in listener.incoming() {
        if !handle_socket_connection(stream, &sender, &repaint_ctx) {
            return;
        }
    }
}

fn handle_socket_connection(
    stream: std::io::Result<UnixStream>,
    sender: &mpsc::Sender<OpenRequest>,
    repaint_ctx: &egui::Context,
) -> bool {
    let stream = match stream {
        Ok(stream) => stream,
        Err(error) => {
            tracing::warn!(?error, "single-instance socket accept failed");
            return true;
        }
    };
    match handle_socket_open_request(stream, sender, repaint_ctx) {
        Ok(true) => true,
        Ok(false) => false,
        Err(error) => {
            tracing::warn!(?error, "single-instance socket receive failed");
            true
        }
    }
}

/// Send an unacknowledged request with paths; success means the bytes were written
/// to the socket. An empty path list returns success without connecting.
pub(super) fn send_socket_open_request(request: &OpenRequest) -> Result<()> {
    if request.paths.is_empty() {
        return Ok(());
    }
    let path = socket_path().context("locating single-instance socket")?;
    let payload = serialize_request(request)?;
    let mut stream = connect_socket(&path)
        .with_context(|| format!("connecting single-instance socket {}", path.display()))?;
    stream
        .write_all(&payload)
        .context("writing single-instance socket request")?;
    Ok(())
}

/// `Unavailable` falls back to the disk queue; `Unconfirmed` may already be queued.
pub(super) enum NativeSocketOutcome {
    Accepted,
    Unavailable,
    Unconfirmed,
}

/// Probe support, send the request, then require an acknowledgment; `Unavailable`
/// when no socket answers, `Unconfirmed` when the write or acknowledgment fails.
pub(super) fn send_native_socket_open_request(payload: &[u8]) -> NativeSocketOutcome {
    let Some(path) = socket_path() else {
        return NativeSocketOutcome::Unavailable;
    };
    if !probe_socket(&path) {
        return NativeSocketOutcome::Unavailable;
    }

    let Ok(mut stream) = connect_socket(&path) else {
        return NativeSocketOutcome::Unavailable;
    };
    if stream.write_all(payload).is_err() || stream.shutdown(Shutdown::Write).is_err() {
        return NativeSocketOutcome::Unconfirmed;
    }
    let mut response = [0u8; OPEN_REQUEST_ACK.len()];
    if stream.read_exact(&mut response).is_ok() && response == OPEN_REQUEST_ACK {
        NativeSocketOutcome::Accepted
    } else {
        NativeSocketOutcome::Unconfirmed
    }
}

fn connect_socket(path: &Path) -> std::io::Result<UnixStream> {
    let stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(SOCKET_READ_TIMEOUT))?;
    stream.set_write_timeout(Some(SOCKET_WRITE_TIMEOUT))?;
    Ok(stream)
}

fn probe_socket(path: &Path) -> bool {
    let Ok(mut stream) = connect_socket(path) else {
        return false;
    };
    if stream.write_all(&CAPABILITY_PROBE).is_err() || stream.shutdown(Shutdown::Write).is_err() {
        return false;
    }
    let mut response = [0u8; CAPABILITY_ACK.len()];
    stream.read_exact(&mut response).is_ok() && response == CAPABILITY_ACK
}

fn xdg_runtime_dir_from(value: Option<PathBuf>) -> Option<PathBuf> {
    value.filter(|base| base.is_absolute())
}

fn xdg_runtime_dir() -> Option<PathBuf> {
    xdg_runtime_dir_from(std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from))
}

fn socket_path() -> Option<PathBuf> {
    xdg_runtime_dir().map(|base| base.join("occluview").join(SOCKET_NAME))
}

fn lock_file_path() -> Option<PathBuf> {
    xdg_runtime_dir()
        .map(|base| base.join("occluview").join(LOCK_FILE_NAME))
        .or_else(|| {
            crate::desktop::app_paths::app_state_dir().map(|base| base.join(LOCK_FILE_NAME))
        })
}

fn acquire_lock_file(lock_path: PathBuf) -> Result<SingleInstance> {
    super::lock::ensure_lock_directory(&lock_path).context("creating single-instance directory")?;

    let lock_file =
        super::lock::open_lock_file(&lock_path).context("opening single-instance lock file")?;
    let Some(mut lock_file) = super::lock::try_lock_file(lock_file)? else {
        return Ok(SingleInstance {
            lock_file: None,
            secondary: true,
        });
    };
    // Ownership is established before publishing the diagnostic PID.
    lock_file
        .set_len(0)
        .context("clearing single-instance PID")?;
    writeln!(lock_file, "{}", std::process::id()).context("writing single-instance lock file")?;
    Ok(SingleInstance {
        lock_file: Some(lock_file),
        secondary: false,
    })
}

fn bind_socket_listener() -> std::io::Result<UnixListener> {
    let path = socket_path().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is not set")
    })?;
    bind_listener_at(&path)
}

fn bind_listener_at(path: &Path) -> std::io::Result<UnixListener> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(PRIVATE_DIR_MODE))?;
    }
    occluview_formats::remove_best_effort(path);
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(PRIVATE_FILE_MODE))?;
    Ok(listener)
}

fn handle_socket_open_request(
    mut stream: UnixStream,
    sender: &mpsc::Sender<OpenRequest>,
    repaint_ctx: &egui::Context,
) -> std::io::Result<bool> {
    stream.set_read_timeout(Some(SOCKET_READ_TIMEOUT))?;
    stream.set_write_timeout(Some(SOCKET_WRITE_TIMEOUT))?;
    let mut bytes = Vec::new();
    (&mut stream)
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "single-instance socket request exceeds max size",
        ));
    }
    if is_capability_probe(&bytes) {
        stream.write_all(&CAPABILITY_ACK)?;
        return Ok(true);
    }
    let native_request = is_native_request(&bytes);
    let request = parse_request(&bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    if request.paths.is_empty() {
        return Ok(true);
    }
    if sender.send(request).is_err() {
        return Ok(false);
    }
    super::request_open_handoff_repaint(repaint_ctx);
    if native_request {
        stream.write_all(&OPEN_REQUEST_ACK)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
