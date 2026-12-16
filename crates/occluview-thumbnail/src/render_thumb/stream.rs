//! Stream-backed thumbnail jobs, reservations, deadlines, and placeholder fallbacks.

use std::sync::Arc;
use std::time::{Duration, Instant};

use occluview_render::{RenderDeadline, ThumbnailSpec};

use crate::ThumbnailError;
use crate::placeholder::placeholder_thumbnail;

use super::cache::{ThumbnailRequestKey, thumbnail_background_key, thumbnail_stream_cache};
use super::concurrency::{
    self, ThumbnailJobPermit, ThumbnailJobProgress, render_coalesced_thumbnail_by,
    run_thumbnail_job_by_deadline, run_thumbnail_job_with_permit,
};
use super::fallback::placeholder_for_oversize_input;
use super::limits::MAX_THUMBNAIL_INPUT_BYTES;
use super::loading::load_thumbnail_mesh_from_bytes_kind;
use super::outcome::{
    ThumbnailAttempt, thumbnail_attempt_for_job_result, thumbnail_attempt_for_worker_outcome,
};
use super::preflight::{
    StreamThumbnailPreflightError, StreamThumbnailRenderPlan, prepare_stream_thumbnail_render,
};
use super::rendering;
use super::request::{DEFAULT_THUMBNAIL_TIMEOUT, ThumbnailRenderRequest};

/// A reserved stream job lane; dropping it unused releases the lane.
pub struct ThumbnailJobReservation {
    permit: ThumbnailJobPermit,
    request: ThumbnailRenderRequest,
}

pub(super) struct StreamThumbnailJob {
    pub(super) extension: Option<String>,
    pub(super) bytes: Arc<[u8]>,
    pub(super) spec: ThumbnailSpec,
    pub(super) request: ThumbnailRenderRequest,
}

/// Reserve one stream job lane for `request`; `None` if no lane frees before its response deadline.
#[must_use]
pub fn reserve_thumbnail_stream_job_for_request(
    request: ThumbnailRenderRequest,
) -> Option<ThumbnailJobReservation> {
    concurrency::ThumbnailJobGate::shared()
        .acquire_by(request.response_deadline())
        .map(|permit| ThumbnailJobReservation { permit, request })
}

/// Render stream bytes on a worker with the default timeout, or a placeholder.
#[must_use]
pub fn render_thumbnail_or_placeholder(
    extension: Option<&str>,
    bytes: &[u8],
    spec: ThumbnailSpec,
) -> Vec<u8> {
    render_thumbnail_or_placeholder_with_timeout(extension, bytes, spec, DEFAULT_THUMBNAIL_TIMEOUT)
}

/// Render stream bytes on a worker, waiting at most `timeout`, or a placeholder.
#[must_use]
pub fn render_thumbnail_or_placeholder_with_timeout(
    extension: Option<&str>,
    bytes: &[u8],
    spec: ThumbnailSpec,
    timeout: Duration,
) -> Vec<u8> {
    if bytes.len() > MAX_THUMBNAIL_INPUT_BYTES {
        return placeholder_for_oversize_input(spec, bytes.len());
    }
    let extension = extension.map(ToOwned::to_owned);
    let bytes = Arc::<[u8]>::from(bytes.to_vec());
    try_render_thumbnail_shared_with_request(
        extension,
        bytes,
        spec,
        ThumbnailRenderRequest::new(timeout),
    )
    .into_pixels_or_placeholder(spec)
}

/// Render shared bytes on a worker, waiting at most `timeout`.
#[must_use]
pub fn try_render_thumbnail_shared(
    extension: Option<String>,
    bytes: Arc<[u8]>,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> ThumbnailAttempt {
    try_render_thumbnail_shared_with_request(
        extension,
        bytes,
        spec,
        ThumbnailRenderRequest::new(timeout),
    )
}

/// Render shared bytes on a worker bounded by `request`'s response deadline; oversize input
/// and reproducible decode failures return placeholders, other failures are transient.
#[must_use]
pub fn try_render_thumbnail_shared_with_request(
    extension: Option<String>,
    bytes: Arc<[u8]>,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
) -> ThumbnailAttempt {
    try_render_thumbnail_shared_impl(extension, bytes, spec, request, None)
}

/// Render shared bytes on the lane reserved by [`reserve_thumbnail_stream_job_for_request`].
#[must_use]
pub fn try_render_thumbnail_shared_with_reservation(
    extension: Option<String>,
    bytes: Arc<[u8]>,
    spec: ThumbnailSpec,
    reservation: ThumbnailJobReservation,
) -> ThumbnailAttempt {
    try_render_thumbnail_shared_impl(
        extension,
        bytes,
        spec,
        reservation.request,
        Some(reservation),
    )
}

fn try_render_thumbnail_shared_impl(
    extension: Option<String>,
    bytes: Arc<[u8]>,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    reservation: Option<ThumbnailJobReservation>,
) -> ThumbnailAttempt {
    if Instant::now() >= request.response_deadline() {
        return ThumbnailAttempt::TransientFailure;
    }
    if bytes.len() > MAX_THUMBNAIL_INPUT_BYTES {
        return ThumbnailAttempt::Bitmap(placeholder_for_oversize_input(spec, bytes.len()));
    }

    let worker_request = reservation.as_ref().map_or(request, |reserved| {
        debug_assert_eq!(
            request.response_deadline(),
            reserved.request.response_deadline(),
            "the copied stream must keep the reservation's original response deadline"
        );
        reserved.request
    });
    let work = move |progress| {
        render_stream_thumbnail_worker(
            StreamThumbnailJob {
                extension,
                bytes,
                spec,
                request: worker_request,
            },
            progress,
            prepare_stream_thumbnail_render,
        );
    };
    let outcome = match reservation {
        Some(reserved) => run_thumbnail_job_with_permit(
            reserved.permit,
            reserved.request.response_deadline(),
            work,
        ),
        None => run_thumbnail_job_by_deadline(request.response_deadline(), work),
    };
    thumbnail_attempt_for_worker_outcome(outcome, worker_request, "stream")
}

/// Worker body for one stream thumbnail; sends `Finished` progress on every return path.
pub(super) fn render_stream_thumbnail_worker<F>(
    job: StreamThumbnailJob,
    progress: std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>,
    prepare: F,
) where
    F: FnOnce(
        Option<&str>,
        &[u8],
    ) -> Result<StreamThumbnailRenderPlan, StreamThumbnailPreflightError>,
{
    let StreamThumbnailJob {
        extension,
        bytes,
        spec,
        request,
    } = job;
    let preflight = prepare(extension.as_deref(), bytes.as_ref());
    if Instant::now() >= request.response_deadline() {
        // Receiver gone after a timeout, the finish notification is best-effort.
        let _ = progress.send(ThumbnailJobProgress::Finished(
            ThumbnailAttempt::TransientFailure,
        ));
        return;
    }
    let plan = match preflight {
        Ok(plan) => plan,
        Err(StreamThumbnailPreflightError::Oversize { byte_len }) => {
            // Receiver gone after a timeout, the finish notification is best-effort.
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                placeholder_for_oversize_input(spec, byte_len),
            )));
            return;
        }
        Err(StreamThumbnailPreflightError::Format(error)) => {
            // Deterministic: inference depends only on the extension and bytes.
            tracing::warn!(
                ?error,
                "thumbnail stream format inference failed; returning placeholder"
            );
            // Receiver gone after a timeout, the finish notification is best-effort.
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                placeholder_thumbnail(spec),
            )));
            return;
        }
    };

    let cached = thumbnail_stream_cache().lock().ok().and_then(|mut cache| {
        cache.get_with_background(
            &plan.cache_key,
            spec.size_px,
            thumbnail_background_key(spec.background),
        )
    });
    if let Some(pixels) = cached {
        // Receiver gone after a timeout, the finish notification is best-effort.
        let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
            pixels,
        )));
        return;
    }

    let inflight_key = ThumbnailRequestKey::Stream {
        cache_key: plan.cache_key.clone(),
        size_px: spec.size_px,
        background: thumbnail_background_key(spec.background),
    };
    let cache_key_for_store = plan.cache_key;
    let kind = plan.kind;
    let progress_for_render = progress.clone();
    let attempt =
        render_coalesced_thumbnail_by(inflight_key, request.response_deadline(), move || {
            let result = (|| -> Result<Vec<u8>, ThumbnailError> {
                let mesh = load_thumbnail_mesh_from_bytes_kind(kind, bytes.as_ref())?;
                // Receiver gone after a timeout, the prepared notification is best-effort.
                let _ = progress_for_render.send(ThumbnailJobProgress::Prepared);
                rendering::render_mesh_thumbnail_with_adapter_policy(
                    mesh,
                    spec,
                    RenderDeadline::at(request.cache_warm_deadline()),
                    request.adapter_policy(),
                )
            })();
            if let Ok(pixels) = &result
                && let Ok(mut cache) = thumbnail_stream_cache().lock()
            {
                cache.insert_with_background(
                    cache_key_for_store,
                    spec.size_px,
                    thumbnail_background_key(spec.background),
                    pixels,
                );
            }
            thumbnail_attempt_for_job_result(result, spec, "stream")
        });
    // Receiver gone after a timeout, the finish notification is best-effort.
    let _ = progress.send(ThumbnailJobProgress::Finished(attempt));
}
