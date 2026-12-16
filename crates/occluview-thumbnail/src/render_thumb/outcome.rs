//! Thumbnail attempt outcomes and conversion to pixels or placeholders.

use std::time::{Duration, Instant};

use occluview_formats::FormatError;
use occluview_render::ThumbnailSpec;

use crate::ThumbnailError;
use crate::placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind};

use super::concurrency::ThumbnailJobOutcome;
use super::fallback::placeholder_kind_for_error;
use super::request::ThumbnailRenderRequest;

/// Result of one request; a transient failure is never cached.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ThumbnailAttempt {
    /// RGBA8 pixels of one square image, rows top to bottom.
    Bitmap(Vec<u8>),
    /// No cacheable verdict; the caller reports a failure for this request.
    TransientFailure,
}

impl ThumbnailAttempt {
    /// Pixels for display, with a placeholder for a transient failure.
    #[must_use]
    pub fn into_pixels_or_placeholder(self, spec: ThumbnailSpec) -> Vec<u8> {
        match self {
            Self::Bitmap(pixels) => pixels,
            Self::TransientFailure => placeholder_thumbnail(spec),
        }
    }
}

pub(super) fn thumbnail_attempt_for_worker_outcome(
    outcome: ThumbnailJobOutcome<ThumbnailAttempt>,
    request: ThumbnailRenderRequest,
    source: &'static str,
) -> ThumbnailAttempt {
    let timeout = request.response_timeout();
    match outcome {
        ThumbnailJobOutcome::Finished(attempt) => {
            thumbnail_attempt_for_finished_outcome(attempt, request, source)
        }
        ThumbnailJobOutcome::SetupTimedOut => thumbnail_attempt_for_setup_timeout(timeout, source),
        ThumbnailJobOutcome::RenderTimedOut => {
            thumbnail_attempt_for_render_timeout(timeout, source)
        }
        ThumbnailJobOutcome::Failed => thumbnail_attempt_for_worker_failure(source),
    }
}

fn thumbnail_attempt_for_finished_outcome(
    attempt: ThumbnailAttempt,
    request: ThumbnailRenderRequest,
    source: &'static str,
) -> ThumbnailAttempt {
    if Instant::now() < request.response_deadline() {
        attempt
    } else {
        tracing::warn!(
            response_timeout = ?request.response_timeout(),
            source,
            "thumbnail completion arrived after the response deadline; reporting transient failure"
        );
        ThumbnailAttempt::TransientFailure
    }
}

fn thumbnail_attempt_for_setup_timeout(
    timeout: Duration,
    source: &'static str,
) -> ThumbnailAttempt {
    tracing::warn!(
        ?timeout,
        source,
        "thumbnail exceeded its end-to-end budget before preparation completed; reporting transient failure"
    );
    ThumbnailAttempt::TransientFailure
}

fn thumbnail_attempt_for_render_timeout(
    timeout: Duration,
    source: &'static str,
) -> ThumbnailAttempt {
    tracing::warn!(
        ?timeout,
        source,
        "thumbnail render timed out after renderer checkout; reporting transient failure"
    );
    ThumbnailAttempt::TransientFailure
}

fn thumbnail_attempt_for_worker_failure(source: &'static str) -> ThumbnailAttempt {
    tracing::warn!(
        source,
        "thumbnail worker failed; reporting transient failure"
    );
    ThumbnailAttempt::TransientFailure
}

pub(super) fn thumbnail_attempt_for_job_result(
    result: Result<Vec<u8>, ThumbnailError>,
    spec: ThumbnailSpec,
    source: &'static str,
) -> ThumbnailAttempt {
    match result {
        Ok(pixels) => ThumbnailAttempt::Bitmap(pixels),
        Err(error) => thumbnail_attempt_for_job_error(error, spec, source),
    }
}

fn thumbnail_attempt_for_job_error(
    error: ThumbnailError,
    spec: ThumbnailSpec,
    source: &'static str,
) -> ThumbnailAttempt {
    match &error {
        ThumbnailError::Format(FormatError::Deferred { .. }) => {
            thumbnail_attempt_for_deferred_error(&error, source)
        }
        ThumbnailError::Format(FormatError::Io(_)) => {
            thumbnail_attempt_for_decode_io_error(&error, source)
        }
        ThumbnailError::Format(_) => thumbnail_attempt_for_decode_placeholder(&error, spec, source),
        ThumbnailError::Render(_) => thumbnail_attempt_for_render_error(&error, source),
    }
}

fn thumbnail_attempt_for_deferred_error(
    error: &ThumbnailError,
    source: &'static str,
) -> ThumbnailAttempt {
    tracing::warn!(
        ?error,
        source,
        "thumbnail source needs a supported feature or key unavailable in this process; reporting transient failure"
    );
    ThumbnailAttempt::TransientFailure
}

fn thumbnail_attempt_for_decode_io_error(
    error: &ThumbnailError,
    source: &'static str,
) -> ThumbnailAttempt {
    tracing::warn!(
        ?error,
        source,
        "thumbnail source I/O failed mid-decode; reporting transient failure"
    );
    ThumbnailAttempt::TransientFailure
}

fn thumbnail_attempt_for_decode_placeholder(
    error: &ThumbnailError,
    spec: ThumbnailSpec,
    source: &'static str,
) -> ThumbnailAttempt {
    let kind = placeholder_kind_for_error(error);
    tracing::warn!(
        ?error,
        ?kind,
        source,
        "thumbnail decode failed; returning placeholder verdict"
    );
    ThumbnailAttempt::Bitmap(placeholder_thumbnail_kind(spec, kind))
}

fn thumbnail_attempt_for_render_error(
    error: &ThumbnailError,
    source: &'static str,
) -> ThumbnailAttempt {
    tracing::warn!(
        ?error,
        source,
        "thumbnail render failed; reporting transient failure"
    );
    ThumbnailAttempt::TransientFailure
}
