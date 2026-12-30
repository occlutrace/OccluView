//! Single-window handoff for file-association launches.
#![allow(
    unsafe_code,
    reason = "Per-platform handoff FFI with a SAFETY note on each unsafe block."
)]

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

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

#[cfg(any(test, feature = "test-support"))]
mod test_support;

#[cfg(all(not(windows), not(target_os = "macos")))]
mod unix;

#[cfg(windows)]
mod windows;

pub use activation::{RaiseTarget, capture_activation_token, complete_startup_notification};

/// Failure while locking, framing, or delivering a single-instance handoff.
#[derive(Debug, thiserror::Error)]
pub enum SingleInstanceError {
    /// A request payload or protocol field failed validation.
    #[error("{0}")]
    Request(String),
    /// The running instance cannot accept native paths from this build.
    #[error("{0}")]
    PeerUnsupported(String),
    /// The running instance did not confirm receipt of the handoff.
    #[error("{0}")]
    HandoffUnconfirmed(String),
    /// A required platform or state path was unavailable.
    #[error("{context}")]
    Missing {
        /// Name of the missing platform or state path.
        context: String,
    },
    /// A platform operation failed.
    #[error("{context}: {source}")]
    External {
        /// Operation or resource that failed.
        context: String,
        /// Underlying platform, I/O, or conversion error.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

/// Result type used by the single-instance subsystem.
pub type SingleInstanceResult<T> = std::result::Result<T, SingleInstanceError>;

type Result<T> = SingleInstanceResult<T>;

impl SingleInstanceError {
    fn request(detail: impl Into<String>) -> Self {
        Self::Request(detail.into())
    }

    fn missing(context: impl Into<String>) -> Self {
        Self::Missing {
            context: context.into(),
        }
    }

    fn external(
        context: impl Into<String>,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::External {
            context: context.into(),
            source: Box::new(source),
        }
    }
}

impl From<std::io::Error> for SingleInstanceError {
    fn from(source: std::io::Error) -> Self {
        Self::external("single-instance I/O error", source)
    }
}

impl From<std::num::TryFromIntError> for SingleInstanceError {
    fn from(source: std::num::TryFromIntError) -> Self {
        Self::external("single-instance integer conversion", source)
    }
}

#[cfg(target_os = "linux")]
impl From<x11rb::errors::ConnectError> for SingleInstanceError {
    fn from(source: x11rb::errors::ConnectError) -> Self {
        Self::external("connecting to the X11 server", source)
    }
}

#[cfg(target_os = "linux")]
impl From<x11rb::errors::ConnectionError> for SingleInstanceError {
    fn from(source: x11rb::errors::ConnectionError) -> Self {
        Self::external("X11 window activation", source)
    }
}

#[cfg(target_os = "linux")]
impl From<x11rb::errors::ReplyError> for SingleInstanceError {
    fn from(source: x11rb::errors::ReplyError) -> Self {
        Self::external("X11 window activation", source)
    }
}

#[cfg(target_os = "linux")]
impl From<x11rb::errors::ReplyOrIdError> for SingleInstanceError {
    fn from(source: x11rb::errors::ReplyOrIdError) -> Self {
        Self::external("X11 window activation", source)
    }
}

trait Context<T> {
    fn context(self, context: &'static str) -> Result<T>;
    #[cfg(not(windows))]
    fn with_context<F: FnOnce() -> String>(self, context: F) -> Result<T>;
}

impl<T> Context<T> for Option<T> {
    fn context(self, context: &'static str) -> Result<T> {
        self.ok_or_else(|| SingleInstanceError::missing(context))
    }

    #[cfg(not(windows))]
    fn with_context<F: FnOnce() -> String>(self, context: F) -> Result<T> {
        self.ok_or_else(|| SingleInstanceError::missing(context()))
    }
}

impl<T, E> Context<T> for std::result::Result<T, E>
where
    E: std::error::Error + Send + Sync + 'static,
{
    fn context(self, context: &'static str) -> Result<T> {
        self.map_err(|error| SingleInstanceError::external(context, error))
    }

    #[cfg(not(windows))]
    fn with_context<F: FnOnce() -> String>(self, context: F) -> Result<T> {
        self.map_err(|error| SingleInstanceError::external(context(), error))
    }
}

/// Register the Finder launch observer before the event loop. macOS only.
pub fn install_open_files_at_launch() {
    #[cfg(target_os = "macos")]
    macos_open_files::install_when_launching();
}

/// Install the Finder document-open handler. macOS only.
pub fn install_open_files() {
    #[cfg(target_os = "macos")]
    macos_open_files::install();
}

/// One file-open handoff: forwarded launch paths and an optional activation token.
#[derive(Clone, Debug, Default)]
pub struct OpenRequest {
    /// File paths to open in the running instance.
    pub paths: Vec<PathBuf>,
    /// Optional platform activation token for raising the window.
    pub activation_token: Option<String>,
}

const OPEN_REQUEST_DIR: &str = "open-requests";

const FALLBACK_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[cfg(not(windows))]
const OPEN_REQUEST_WAKE_BURST_INTERVAL: Duration = Duration::from_millis(25);

#[cfg(not(windows))]
const OPEN_REQUEST_WAKE_BURST_STEPS: usize = 48;

/// Guard holding the per-user single-instance lock until dropped.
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
    pub fn acquire() -> SingleInstanceResult<Self> {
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

    /// Whether another instance already held the lock when this one acquired it.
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
            drop(unsafe { CloseHandle(handle) });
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
/// Returns an error when a path is not absolute, or the request cannot be encoded or
/// delivered, including when the peer cannot accept native paths or does not confirm the
/// handoff.
pub fn write_open_request(
    request: &OpenRequest,
    peer_unsupported: &str,
    handoff_unconfirmed: &str,
) -> SingleInstanceResult<()> {
    check_paths_are_absolute(request)?;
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

/// The receiving window has its own current directory, where a relative path names another file.
fn check_paths_are_absolute(request: &OpenRequest) -> Result<()> {
    match request.paths.iter().find(|path| !path.is_absolute()) {
        Some(path) => Err(SingleInstanceError::request(format!(
            "cannot hand over a path without its directory: {}",
            path.display()
        ))),
        None => Ok(()),
    }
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
            return Err(SingleInstanceError::HandoffUnconfirmed(
                handoff_unconfirmed.to_owned(),
            ));
        }
        unix::NativeSocketOutcome::Unavailable => {}
    }

    match fallback::write_native_disk_open_request(&payload)? {
        fallback::NativeDiskOutcome::Accepted => Ok(()),
        fallback::NativeDiskOutcome::Unsupported => Err(SingleInstanceError::PeerUnsupported(
            peer_unsupported.to_owned(),
        )),
        fallback::NativeDiskOutcome::Unconfirmed => Err(SingleInstanceError::HandoffUnconfirmed(
            handoff_unconfirmed.to_owned(),
        )),
    }
}

/// Incoming open requests collected from platform listeners and disk fallback.
pub struct OpenRequestListener {
    receiver: Receiver<OpenRequest>,
    /// Keeps the disk fallback poller alive; it stops when dropped.
    _listener_alive: std::sync::Arc<()>,
}

impl OpenRequestListener {
    /// Start the platform and disk-fallback listeners; incoming work requests repaint.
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

    /// Drain all open requests received since the previous call.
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

#[cfg(test)]
mod tests;
