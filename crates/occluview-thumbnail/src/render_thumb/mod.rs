//! Platform-neutral thumbnail pipeline.
//!
//! [`render_thumbnail`] loads bytes through `occluview-formats`, frames the
//! mesh with the dental occlusal preset (falling back to another preset for an
//! edge-on view), and renders an offscreen RGBA8 frame through
//! `occluview-render`. Thumbnails use the same framing as the app viewport.

#![cfg_attr(
    test,
    allow(
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::expect_used
    )
)]

use crate::ThumbnailError;
#[cfg(test)]
use crate::placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind};
#[cfg(test)]
use occluview_formats::FormatError;
#[cfg(test)]
use loading::{
    load_thumbnail_mesh_from_bytes_kind, load_thumbnail_mesh_from_file,
    load_thumbnail_mesh_from_opened_file, thumbnail_format_kind_from_file_bytes,
};
use loading::load_thumbnail_mesh_from_bytes;
#[cfg(test)]
use preflight::{prepare_file_thumbnail_render, prepare_stream_thumbnail_render};
#[cfg(test)]
use occluview_render::AdapterPolicy;
use occluview_render::{RenderDeadline, ThumbnailSpec};
#[cfg(test)]
use std::sync::Condvar;
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(test)]
use std::time::{Duration, Instant};

mod cache;
mod concurrency;
mod fallback;
mod file;
mod loading;
mod outcome;
mod preflight;
mod rendering;
mod request;
mod stream;

#[cfg(test)]
mod tests;

#[cfg(test)]
use file::FileThumbnailCacheKeys;
#[cfg(test)]
use file::file_thumbnail_can_share_primary_bytes;
#[cfg(test)]
use file::render_file_thumbnail_job;
#[cfg(test)]
use outcome::thumbnail_attempt_for_job_outcome;
#[cfg(test)]
use stream::render_stream_thumbnail_worker;
pub use fallback::placeholder_for_oversize_input;
pub use file::{
    render_thumbnail_file, render_thumbnail_file_or_placeholder,
    render_thumbnail_file_or_placeholder_with_timeout, try_render_thumbnail_file,
    try_render_thumbnail_file_with_request,
};
pub use outcome::ThumbnailAttempt;
pub use request::{DEFAULT_THUMBNAIL_TIMEOUT, ThumbnailRenderRequest, prewarm_thumbnail_renderer};
pub use stream::{
    ThumbnailJobReservation, render_thumbnail_or_placeholder,
    render_thumbnail_or_placeholder_with_timeout,
    render_thumbnail_shared_or_placeholder_with_timeout, reserve_thumbnail_stream_job,
    reserve_thumbnail_stream_job_for_request, try_render_thumbnail_shared,
    try_render_thumbnail_shared_with_request, try_render_thumbnail_shared_with_reservation,
};

/// Maximum stream size the shell thumbnail path will parse.
pub const MAX_THUMBNAIL_INPUT_BYTES: usize = 192 * 1024 * 1024;
/// Maximum local-file thumbnail input size, bounding the owned read buffer.
pub const MAX_THUMBNAIL_FILE_BYTES: usize = 512 * 1024 * 1024;

static THUMBNAIL_INFLIGHT: OnceLock<
    Mutex<std::collections::HashMap<ThumbnailRequestKey, Arc<concurrency::InflightThumbnail>>>,
> = OnceLock::new();
static THUMBNAIL_FILE_CACHE: OnceLock<Mutex<cache::ThumbnailFileCache>> = OnceLock::new();
static THUMBNAIL_FILE_CONTENT_CACHE: OnceLock<Mutex<cache::ThumbnailFileContentCache>> =
    OnceLock::new();
static THUMBNAIL_STREAM_CACHE: OnceLock<Mutex<cache::ThumbnailStreamCache>> = OnceLock::new();
static THUMBNAIL_RENDERER_POOL: OnceLock<ThumbnailRendererPool> = OnceLock::new();
static THUMBNAIL_JOB_GATE: OnceLock<concurrency::ThumbnailJobGate> = OnceLock::new();

use concurrency::{
    ThumbnailJobOutcome, ThumbnailJobPermit, ThumbnailJobProgress, ThumbnailRendererPool,
    render_coalesced_thumbnail_by, run_thumbnail_job_with_permit, run_thumbnail_job_by_deadline,
};
#[cfg(test)]
use concurrency::render_coalesced_thumbnail;
#[cfg(test)]
use concurrency::ThumbnailJobGate;
use cache::{
    FileThumbnailPreflightError, StreamThumbnailPreflightError, ThumbnailFileCacheKey,
    ThumbnailFileContentKey, ThumbnailFileMetadata, ThumbnailRequestKey, input_too_large_error,
    thumbnail_background_key, thumbnail_file_cache, thumbnail_file_content_cache,
    thumbnail_file_content_key, thumbnail_stream_cache,
};

#[cfg(test)]
static THUMBNAIL_FILE_CACHE_CHANGED: OnceLock<(Mutex<()>, Condvar)> = OnceLock::new();

#[cfg(test)]
fn thumbnail_file_cache_changed() -> &'static (Mutex<()>, Condvar) {
    THUMBNAIL_FILE_CACHE_CHANGED.get_or_init(|| (Mutex::new(()), Condvar::new()))
}

#[cfg(test)]
fn notify_thumbnail_file_cache_changed() {
    let (lock, changed) = thumbnail_file_cache_changed();
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    changed.notify_all();
}

#[cfg(test)]
fn wait_for_thumbnail_file_cache(timeout: Duration, mut cached: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    let (lock, changed) = thumbnail_file_cache_changed();
    let mut guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    loop {
        if cached() {
            return true;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return false;
        };
        let (next_guard, result) = changed
            .wait_timeout(guard, remaining)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard = next_guard;
        if result.timed_out() && !cached() {
            return false;
        }
    }
}

/// Load `bytes` (a file with the given lowercase extension, no dot) and render
/// a thumbnail per `spec`. Returns RGBA8 pixels in row-major order, length
/// `spec.size_px * spec.size_px * 4`, top-to-bottom.
///
/// Blocking: runs the offscreen render to completion on the calling thread.
///
/// # Errors
/// See [`ThumbnailError`]. The shell layer translates decode errors into a
/// branded placeholder and transient errors into a failure `HRESULT`.
pub fn render_thumbnail(
    extension: &str,
    bytes: &[u8],
    spec: ThumbnailSpec,
) -> Result<Vec<u8>, ThumbnailError> {
    render_thumbnail_bytes(Some(extension), bytes, spec)
}

/// Load `bytes` with an optional file extension hint and render a thumbnail.
///
/// Use this for shell streams, where Windows may not provide a file path. It
/// never falls back to a fake default extension.
///
/// # Errors
/// Returns [`ThumbnailError::Format`] if inference or parsing fails, and
/// [`ThumbnailError::Render`] if offscreen rendering fails.
pub fn render_thumbnail_bytes(
    extension: Option<&str>,
    bytes: &[u8],
    spec: ThumbnailSpec,
) -> Result<Vec<u8>, ThumbnailError> {
    let mesh = load_thumbnail_mesh_from_bytes(extension, bytes)?;
    rendering::render_mesh_thumbnail(mesh, spec, RenderDeadline::after(DEFAULT_THUMBNAIL_TIMEOUT))
}
