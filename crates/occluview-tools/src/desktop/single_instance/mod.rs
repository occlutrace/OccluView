//! Single-window handoff for file-association launches.
#![allow(
    unsafe_code,
    reason = "Per-platform handoff FFI with a SAFETY note on each unsafe block."
)]

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use anyhow::{Context, Result};
use eframe::egui;

#[cfg(windows)]
use ::windows::Win32::Foundation::{CloseHandle, HANDLE};

mod activation;

mod fallback;

#[cfg(not(windows))]
mod lock;

#[cfg(target_os = "macos")]
mod macos_lock;

#[cfg(target_os = "macos")]
mod macos_open_files;

mod protocol;

#[cfg(all(not(windows), not(target_os = "macos")))]
mod unix;

#[cfg(windows)]
mod windows;

pub use activation::{RaiseTarget, capture_activation_token, complete_startup_notification};

/// Register the Finder launch observer before the event loop. macOS only.
pub fn install_open_files_at_launch() {
    #[cfg(target_os = "macos")]
    macos_open_files::install_when_launching();
}

pub fn install_open_files() {
    #[cfg(target_os = "macos")]
    macos_open_files::install();
}

/// One file-open handoff: forwarded launch paths and an optional activation token.
#[derive(Clone, Debug, Default)]
pub struct OpenRequest {
    pub paths: Vec<PathBuf>,
    pub activation_token: Option<String>,
}

const OPEN_REQUEST_DIR: &str = "open-requests";

const FALLBACK_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[cfg(not(windows))]
const OPEN_REQUEST_WAKE_BURST_INTERVAL: Duration = Duration::from_millis(25);

#[cfg(not(windows))]
const OPEN_REQUEST_WAKE_BURST_STEPS: usize = 48;

pub struct SingleInstance {
    #[cfg(windows)]
    handle: Option<HANDLE>,
    #[cfg(not(windows))]
    lock_file: Option<std::fs::File>,
    secondary: bool,
}

impl SingleInstance {
    /// Acquire the per-user single-instance lock for this process.
    ///
    /// # Errors
    ///
    /// Returns an error when the platform single-instance lock cannot be located,
    /// opened or acquired.
    pub fn acquire() -> Result<Self> {
        #[cfg(windows)]
        {
            windows::acquire()
        }

        #[cfg(target_os = "macos")]
        {
            macos_lock::acquire()
        }

        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            unix::acquire()
        }
    }

    pub const fn is_secondary(&self) -> bool {
        self.secondary
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(handle) = self.handle.take() {
            // Win32 cleanup return intentionally ignored.
            // SAFETY: handle was returned by CreateMutexW and is owned here.
            let _ = unsafe { CloseHandle(handle) };
        }

        #[cfg(not(windows))]
        // The descriptor owns the advisory file lock; leave the inode so no pathname race.
        let _ = self.lock_file.take();
    }
}

/// Send an open request to the running instance or queue it on disk.
///
/// # Errors
///
/// Returns an error when the request cannot be encoded or delivered, including
/// when the peer cannot accept native paths or does not confirm the handoff.
pub fn write_open_request(
    request: &OpenRequest,
    peer_unsupported: &str,
    handoff_unconfirmed: &str,
) -> Result<()> {
    if protocol::request_needs_native_encoding(request) {
        return write_native_path_open_request(request, peer_unsupported, handoff_unconfirmed);
    }

    #[cfg(windows)]
    if windows::send_pipe_open_request(request).is_ok() {
        return Ok(());
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    if unix::send_socket_open_request(request).is_ok() {
        return Ok(());
    }

    fallback::write_disk_open_request(request)
}

fn write_native_path_open_request(
    request: &OpenRequest,
    peer_unsupported: &str,
    handoff_unconfirmed: &str,
) -> Result<()> {
    let payload = protocol::serialize_request(request)
        .context("encoding native file paths for the single-instance handoff")?;

    // A pipe write has no reply, so native paths use an acknowledged transport.
    #[cfg(all(not(windows), not(target_os = "macos")))]
    match unix::send_native_socket_open_request(&payload) {
        unix::NativeSocketOutcome::Accepted => return Ok(()),
        unix::NativeSocketOutcome::Unconfirmed => {
            anyhow::bail!("{handoff_unconfirmed}");
        }
        unix::NativeSocketOutcome::Unavailable => {}
    }

    match fallback::write_native_disk_open_request(&payload)? {
        fallback::NativeDiskOutcome::Accepted => Ok(()),
        fallback::NativeDiskOutcome::Unsupported => {
            anyhow::bail!("{peer_unsupported}");
        }
        fallback::NativeDiskOutcome::Unconfirmed => {
            anyhow::bail!("{handoff_unconfirmed}");
        }
    }
}

pub struct OpenRequestListener {
    receiver: Receiver<OpenRequest>,
    /// Keeps the disk fallback poller alive; it stops when dropped.
    _listener_alive: std::sync::Arc<()>,
}

impl OpenRequestListener {
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests() -> Self {
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        Self {
            receiver,
            _listener_alive: std::sync::Arc::new(()),
        }
    }

    pub fn spawn(repaint_ctx: egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        let listener_alive = std::sync::Arc::new(());
        #[cfg(windows)]
        windows::spawn_pipe_listener(sender.clone(), repaint_ctx.clone());
        #[cfg(all(not(windows), not(target_os = "macos")))]
        unix::spawn_socket_listener(sender.clone(), repaint_ctx.clone());
        fallback::spawn_disk_fallback_listener(
            sender,
            repaint_ctx,
            std::sync::Arc::downgrade(&listener_alive),
        );
        Self {
            receiver,
            _listener_alive: listener_alive,
        }
    }

    pub fn take_requests(&self) -> Vec<OpenRequest> {
        self.receiver.try_iter().collect()
    }
}

fn request_open_handoff_repaint(repaint_ctx: &egui::Context) {
    repaint_ctx.request_repaint();

    #[cfg(not(windows))]
    {
        let repaint_ctx = repaint_ctx.clone();
        std::thread::spawn(move || {
            for _ in 0..OPEN_REQUEST_WAKE_BURST_STEPS {
                std::thread::sleep(OPEN_REQUEST_WAKE_BURST_INTERVAL);
                repaint_ctx.request_repaint();
            }
        });
    }
}
