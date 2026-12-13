use super::fallback::placeholder_for_oversize_input;
use super::loading::load_thumbnail_mesh_from_bytes_kind;
use super::preflight::prepare_stream_thumbnail_render;
use super::outcome::{
    thumbnail_attempt_for_job_outcome, thumbnail_attempt_for_thumbnail_worker_outcome,
};
use super::{
    DEFAULT_THUMBNAIL_TIMEOUT, StreamThumbnailPreflightError, ThumbnailAttempt,
    ThumbnailJobOutcome, ThumbnailJobPermit, ThumbnailJobProgress, ThumbnailRenderRequest,
    ThumbnailRequestKey, cache, concurrency, render_coalesced_thumbnail_by, rendering,
    thumbnail_background_key, thumbnail_stream_cache, run_thumbnail_job_with_permit,
    run_thumbnail_job_by_deadline,
};
use crate::placeholder::placeholder_thumbnail;
use crate::ThumbnailError;
use occluview_render::{RenderDeadline, ThumbnailSpec};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A stream job lane reserved before shell bytes are copied into memory.
///
/// Reserving first bounds how many large streams a mixed folder materializes
/// at once.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct ThumbnailJobReservation {
    permit: ThumbnailJobPermit,
    /// Deadline for the request that took this reservation, set at reservation
    /// time. Slot wait, stream copy, and rendering share this one budget.
    request: ThumbnailRenderRequest,
}

#[must_use]
#[cfg_attr(not(windows), allow(dead_code))]
/// Reserve one bounded stream thumbnail job before copying shell bytes.
pub fn reserve_thumbnail_stream_job(timeout: Duration) -> Option<ThumbnailJobReservation> {
    reserve_thumbnail_stream_job_for_request(ThumbnailRenderRequest::new(timeout))
}

/// Reserve a stream lane under a request deadline fixed at Shell entry.
#[must_use]
#[cfg_attr(not(windows), allow(dead_code))]
pub fn reserve_thumbnail_stream_job_for_request(
    request: ThumbnailRenderRequest,
) -> Option<ThumbnailJobReservation> {
    concurrency::ThumbnailJobGate::shared()
        .acquire_by(request.response_deadline())
        .map(|permit| ThumbnailJobReservation { permit, request })
}

/// Render a thumbnail or return the deterministic fallback placeholder.
///
/// This is the COM-facing safe path: Explorer receives a bitmap even when the
/// file is malformed, unsupported, or rendering fails.
#[must_use]
pub fn render_thumbnail_or_placeholder(
    extension: Option<&str>,
    bytes: &[u8],
    spec: ThumbnailSpec,
) -> Vec<u8> {
    let extension = extension.map(ToOwned::to_owned);
    let bytes = Arc::<[u8]>::from(bytes.to_vec());
    render_thumbnail_shared_or_placeholder_with_timeout(
        extension,
        bytes,
        spec,
        DEFAULT_THUMBNAIL_TIMEOUT,
    )
}

/// Render with a bounded wait or return the deterministic placeholder.
///
/// A worker may finish after the caller returns; its result only reaches the
/// process cache.
#[must_use]
pub fn render_thumbnail_or_placeholder_with_timeout(
    extension: Option<&str>,
    bytes: &[u8],
    spec: ThumbnailSpec,
    timeout: Duration,
) -> Vec<u8> {
    let extension = extension.map(ToOwned::to_owned);
    let bytes = Arc::<[u8]>::from(bytes.to_vec());
    render_thumbnail_shared_or_placeholder_with_timeout(extension, bytes, spec, timeout)
}

#[must_use]
/// Render shared stream bytes with a bounded wait and placeholder fallback.
pub fn render_thumbnail_shared_or_placeholder_with_timeout(
    extension: Option<String>,
    bytes: Arc<[u8]>,
    spec: ThumbnailSpec,
    timeout: Duration,
) -> Vec<u8> {
    try_render_thumbnail_shared_with_request(
        extension,
        bytes,
        spec,
        ThumbnailRenderRequest::new(timeout),
    )
    .into_pixels_or_placeholder(spec)
}

#[must_use]
/// Render shared stream bytes with a bounded wait, reporting transient
/// failures instead of masking them as placeholder pixels.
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

/// Render shared stream bytes for a Shell request whose deadline starts at
/// entry, reporting transient failures instead of cacheable placeholder pixels.
#[must_use]
pub fn try_render_thumbnail_shared_with_request(
    extension: Option<String>,
    bytes: Arc<[u8]>,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
) -> ThumbnailAttempt {
    try_render_thumbnail_shared_impl(extension, bytes, spec, request, None)
}

#[must_use]
#[cfg_attr(not(windows), allow(dead_code))]
/// Render shared stream bytes using an acquired job reservation, reporting
/// transient failures instead of masking them as placeholder pixels.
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
            extension,
            bytes,
            spec,
            worker_request,
            progress,
            prepare_stream_thumbnail_render,
        );
    };
    let outcome = match reservation {
        Some(reserved) => {
            run_thumbnail_job_with_permit(reserved.permit, reserved.request.response_deadline(), work)
        }
        None => run_thumbnail_job_by_deadline(request.response_deadline(), work),
    };
    thumbnail_attempt_for_thumbnail_worker_outcome(outcome, spec, worker_request, "stream")
}

pub(super) fn render_stream_thumbnail_worker<F>(
    extension: Option<String>,
    bytes: Arc<[u8]>,
    spec: ThumbnailSpec,
    request: ThumbnailRenderRequest,
    progress: std::sync::mpsc::SyncSender<ThumbnailJobProgress<ThumbnailAttempt>>,
    prepare: F,
) where
    F: FnOnce(
        Option<&str>,
        &[u8],
    ) -> Result<cache::StreamThumbnailRenderPlan, StreamThumbnailPreflightError>,
{
    // Probe and hash inside the bounded worker. The post-preflight fence stops
    // a late cache hit from answering after the deadline.
    let preflight = prepare(extension.as_deref(), bytes.as_ref());
    if Instant::now() >= request.response_deadline() {
        let _ = progress.send(ThumbnailJobProgress::Finished(
            ThumbnailAttempt::TransientFailure,
        ));
        return;
    }
    let plan = match preflight {
        Ok(plan) => plan,
        Err(StreamThumbnailPreflightError::Oversize { byte_len }) => {
            let _ = progress.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
                placeholder_for_oversize_input(spec, byte_len),
            )));
            return;
        }
        Err(StreamThumbnailPreflightError::Format(error)) => {
            // Deterministic: no shipped reader matches these magic bytes or
            // this extension hint, so a retry cannot change the outcome.
            tracing::warn!(
                ?error,
                "thumbnail stream format inference failed; returning placeholder"
            );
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
                let _ = progress_for_render.send(ThumbnailJobProgress::Prepared);
                rendering::render_mesh_thumbnail_with_adapter_policy(
                    mesh,
                    spec,
                    RenderDeadline::at(request.cache_warm_deadline()),
                    request.adapter_policy(),
                )
            })();
            // The worker may outlive the response deadline while it warms the
            // bounded cache.
            if let Ok(pixels) = &result {
                if let Ok(mut cache) = thumbnail_stream_cache().lock() {
                    cache.insert_with_background(
                        cache_key_for_store,
                        spec.size_px,
                        thumbnail_background_key(spec.background),
                        pixels,
                    );
                }
            }
            thumbnail_attempt_for_job_outcome(
                ThumbnailJobOutcome::Finished(result),
                spec,
                request.response_timeout(),
                "stream",
            )
        });
    let _ = progress.send(ThumbnailJobProgress::Finished(attempt));
}
