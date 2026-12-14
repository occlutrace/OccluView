//! Platform-neutral thumbnail pipeline: load through `occluview-formats`, frame occlusally
//! (a side preset when the mesh projects nearly edge-on), and render offscreen RGBA8.
//!
//! The plain entry points block on the caller. Worker entry points take a job lane and a
//! pooled renderer, and report failures as [`ThumbnailAttempt`] instead of caching them.

use std::sync::{Arc, Mutex, OnceLock};

use occluview_render::{RenderDeadline, ThumbnailSpec};

use crate::ThumbnailError;

use loading::load_thumbnail_mesh_from_bytes;
use concurrency::{
    ThumbnailJobOutcome, ThumbnailJobPermit, ThumbnailJobProgress, ThumbnailRendererPool,
    render_coalesced_thumbnail_by, run_thumbnail_job_with_permit, run_thumbnail_job_by_deadline,
};
use cache::{
    ThumbnailFileCacheKey, ThumbnailFileContentKey, ThumbnailFileMetadata, ThumbnailRequestKey,
    thumbnail_background_key, thumbnail_file_cache, thumbnail_file_content_cache,
    thumbnail_file_content_key, thumbnail_stream_cache,
};

mod cache;
mod concurrency;
mod fallback;
mod file;
mod limits;
mod loading;
mod outcome;
mod preflight;
mod rendering;
mod request;
mod stream;

#[cfg(test)]
mod test_support;

#[cfg(test)]
#[allow(clippy::cast_possible_wrap, clippy::cast_precision_loss)]
mod tests;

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
    render_thumbnail_or_placeholder_with_timeout, reserve_thumbnail_stream_job_for_request,
    try_render_thumbnail_shared, try_render_thumbnail_shared_with_request,
    try_render_thumbnail_shared_with_reservation,
};

pub use limits::{MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES};

static THUMBNAIL_INFLIGHT: OnceLock<
    Mutex<std::collections::HashMap<ThumbnailRequestKey, Arc<concurrency::InflightThumbnail>>>,
> = OnceLock::new();
static THUMBNAIL_FILE_CACHE: OnceLock<Mutex<cache::ThumbnailFileCache>> = OnceLock::new();
static THUMBNAIL_FILE_CONTENT_CACHE: OnceLock<Mutex<cache::ThumbnailFileContentCache>> =
    OnceLock::new();
static THUMBNAIL_STREAM_CACHE: OnceLock<Mutex<cache::ThumbnailStreamCache>> = OnceLock::new();
static THUMBNAIL_RENDERER_POOL: OnceLock<ThumbnailRendererPool> = OnceLock::new();
static THUMBNAIL_JOB_GATE: OnceLock<concurrency::ThumbnailJobGate> = OnceLock::new();

/// Render `bytes` as format `extension` to a `spec`-sized RGBA8 image on the calling thread.
/// # Errors
/// See [`ThumbnailError`].
pub fn render_thumbnail(
    extension: &str,
    bytes: &[u8],
    spec: ThumbnailSpec,
) -> Result<Vec<u8>, ThumbnailError> {
    render_thumbnail_bytes(Some(extension), bytes, spec)
}

/// Render `bytes` as an optional format hint, inferred from the bytes when absent.
/// # Errors
/// [`ThumbnailError::Format`] on parse failure, [`ThumbnailError::Render`] on render failure.
pub fn render_thumbnail_bytes(
    extension: Option<&str>,
    bytes: &[u8],
    spec: ThumbnailSpec,
) -> Result<Vec<u8>, ThumbnailError> {
    let mesh = load_thumbnail_mesh_from_bytes(extension, bytes)?;
    rendering::render_mesh_thumbnail(mesh, spec, RenderDeadline::after(DEFAULT_THUMBNAIL_TIMEOUT))
}
