//! Platform-neutral thumbnail pipeline: load, frame, render offscreen RGBA8.

use occluview_render::{RenderDeadline, ThumbnailSpec};

use crate::ThumbnailError;

#[cfg(test)]
use cache::thumbnail_stream_cache;
use cache::{
    ThumbnailFileCacheKey, ThumbnailFileContentKey, ThumbnailFileMetadata, ThumbnailRequestKey,
    thumbnail_background_key, thumbnail_file_cache, thumbnail_file_content_cache,
    thumbnail_file_content_key,
};
#[cfg(test)]
use concurrency::{ThumbnailJobOutcome, run_thumbnail_job_with_permit};
use concurrency::{
    ThumbnailJobProgress, render_coalesced_thumbnail_by, run_thumbnail_job_by_deadline,
};
use loading::load_thumbnail_mesh_from_bytes;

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
#[allow(
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "thumbnail tests convert pixel dimensions and small fixture coordinates"
)]
mod tests;

pub use fallback::placeholder_for_oversize_input;
pub use file::{
    render_thumbnail_file, render_thumbnail_file_or_placeholder,
    render_thumbnail_file_or_placeholder_with_timeout, try_render_thumbnail_file,
    try_render_thumbnail_file_with_request,
};
pub use loading::thumbnail_mesh_is_renderable;
pub use outcome::ThumbnailAttempt;
pub use request::{DEFAULT_THUMBNAIL_TIMEOUT, ThumbnailRenderRequest, prewarm_thumbnail_renderer};
pub use stream::{
    ThumbnailJobReservation, render_thumbnail_or_placeholder,
    render_thumbnail_or_placeholder_with_timeout, reserve_thumbnail_stream_job_for_request,
    try_render_thumbnail_shared, try_render_thumbnail_shared_with_request,
    try_render_thumbnail_shared_with_reservation,
};

pub use limits::{MAX_THUMBNAIL_FILE_BYTES, MAX_THUMBNAIL_INPUT_BYTES};

/// Render `bytes` as format `extension` to a `spec`-sized RGBA8 image.
///
/// # Errors
/// See [`ThumbnailError`].
pub fn render_thumbnail(
    extension: &str,
    bytes: &[u8],
    spec: ThumbnailSpec,
) -> Result<Vec<u8>, ThumbnailError> {
    render_thumbnail_bytes(Some(extension), bytes, spec)
}

/// Render `bytes` with an optional format hint, inferred from the bytes when absent.
///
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
