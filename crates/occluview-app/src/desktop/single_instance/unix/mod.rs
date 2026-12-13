use super::protocol::{
    is_capability_probe, is_native_request, parse_request, serialize_request,
    CAPABILITY_ACK, CAPABILITY_PROBE, OPEN_REQUEST_ACK, MAX_REQUEST_BYTES,
};
use super::{OpenRequest, SingleInstance};
use anyhow::{Context, Result};
use eframe::egui;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

const SOCKET_NAME: &str = "open-requests.sock";
const LOCK_FILE_NAME: &str = "single-instance.lock";

pub(super) fn acquire() -> Result<SingleInstance> {
    let lock_path = lock_file_path().context("locating single-instance lock file")?;
    acquire_lock_file(lock_path)
}

pub(super) fn spawn_socket_listener(sender: mpsc::Sender<OpenRequest>, repaint_ctx: egui::Context) {
    thread::spawn(move || {
        let listener = match bind_socket_listener() {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(?error, "single-instance socket listener unavailable");
                return;
            }
        };
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(stream) => stream,
                Err(error) => {
                    tracing::warn!(?error, "single-instance socket accept failed");
                    continue;
                }
            };
            match handle_socket_open_request(stream, &sender, &repaint_ctx) {
                Ok(true) => {}
                Ok(false) => return,
                Err(error) => {
                    tracing::warn!(?error, "single-instance socket receive failed");
                }
            }
        }
    });
}

pub(super) fn send_socket_open_request(request: &OpenRequest) -> Result<()> {
    if request.paths.is_empty() {
        return Ok(());
    }
    let path = socket_path().context("locating single-instance socket")?;
    let payload = serialize_request(request)?;
    let mut stream = UnixStream::connect(&path)
        .with_context(|| format!("connecting single-instance socket {}", path.display()))?;
    stream
        .write_all(&payload)
        .context("writing single-instance socket request")?;
    Ok(())
}

pub(super) enum NativeSocketOutcome {
    Accepted,
    Unavailable,
    Unconfirmed,
}

/// Negotiate support without sending paths, then require an acknowledgement
/// after the native request has entered the primary's queue.
pub(super) fn send_native_socket_open_request(payload: &[u8]) -> NativeSocketOutcome {
    let Some(path) = socket_path() else {
        return NativeSocketOutcome::Unavailable;
    };
    if !probe_socket(&path) {
        return NativeSocketOutcome::Unavailable;
    }

    let mut stream = match UnixStream::connect(&path) {
        Ok(stream) => stream,
        Err(_) => return NativeSocketOutcome::Unavailable,
    };
    if stream.set_read_timeout(Some(SOCKET_READ_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(SOCKET_WRITE_TIMEOUT)).is_err()
    {
        return NativeSocketOutcome::Unavailable;
    }
    if stream.write_all(payload).is_err() || stream.shutdown(std::net::Shutdown::Write).is_err() {
        return NativeSocketOutcome::Unconfirmed;
    }
    let mut response = [0u8; OPEN_REQUEST_ACK.len()];
    if stream.read_exact(&mut response).is_ok() && &response == OPEN_REQUEST_ACK {
        NativeSocketOutcome::Accepted
    } else {
        NativeSocketOutcome::Unconfirmed
    }
}

fn probe_socket(path: &std::path::Path) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };
    if stream
        .set_read_timeout(Some(SOCKET_READ_TIMEOUT))
        .is_err()
        || stream
            .set_write_timeout(Some(SOCKET_WRITE_TIMEOUT))
            .is_err()
        || stream.write_all(&CAPABILITY_PROBE).is_err()
        || stream.shutdown(std::net::Shutdown::Write).is_err()
    {
        return false;
    }
    let mut response = [0u8; CAPABILITY_ACK.len()];
    stream.read_exact(&mut response).is_ok() && &response == CAPABILITY_ACK
}

fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .map(|base| base.join("occluview").join(SOCKET_NAME))
}

fn lock_file_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .map(|base| base.join("occluview").join(LOCK_FILE_NAME))
        .or_else(|| {
            crate::desktop::app_paths::app_state_dir().map(|base| base.join(LOCK_FILE_NAME))
        })
}

fn acquire_lock_file(lock_path: PathBuf) -> Result<SingleInstance> {
    if let Some(parent) = lock_path.parent() {
        std::fs::create_dir_all(parent).context("creating single-instance directory")?;
    }

    let mut lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .context("opening single-instance lock file")?;
    match lock_file.try_lock() {
        Ok(()) => {
            // Ownership is established before publishing the diagnostic PID.
            lock_file
                .set_len(0)
                .context("clearing single-instance PID")?;
            writeln!(lock_file, "{}", std::process::id())
                .context("writing single-instance lock file")?;
            Ok(SingleInstance {
                lock_file: Some(lock_file),
                secondary: false,
            })
        }
        Err(std::fs::TryLockError::WouldBlock) => Ok(SingleInstance {
            lock_file: None,
            secondary: true,
        }),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(error).context("acquiring single-instance file lock")
        }
    }
}

fn bind_socket_listener() -> std::io::Result<UnixListener> {
    let path = socket_path().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is not set")
    })?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(&path);
    UnixListener::bind(path)
}

/// Read bound for socket peers, so a peer that connects and stays silent
/// cannot wedge the listener thread.
const SOCKET_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
/// Bound native request and acknowledgement writes to an unresponsive peer.
const SOCKET_WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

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
        stream.write_all(CAPABILITY_ACK)?;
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
        stream.write_all(OPEN_REQUEST_ACK)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
