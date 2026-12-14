use std::time::{Duration, Instant};

use occluview_formats::FormatError;
use occluview_render::ThumbnailSpec;

use crate::placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind};

use super::fallback::placeholder_kind_for_error;
use super::{ThumbnailError, ThumbnailJobOutcome};

/// Result of one thumbnail request. `TransientFailure` must be reported as a
/// failed request, not cached; only verdicts that reproduce may become pixels.
#[derive(Debug, Eq, PartialEq)]
pub enum ThumbnailAttempt {
    /// RGBA8 pixels of one square image, rows top to bottom.
    Bitmap(Vec<u8>),
    /// No verdict inside the budget; the caller reports a failure for this request.
    TransientFailure,
}

impl ThumbnailAttempt {
    /// Collapse to pixels, substituting the deterministic placeholder for a transient failure.
    #[must_use]
    pub fn into_pixels_or_placeholder(self, spec: ThumbnailSpec) -> Vec<u8> {
        match self {
            Self::Bitmap(pixels) => pixels,
            Self::TransientFailure => placeholder_thumbnail(spec),
        }
    }
}

pub(super) fn thumbnail_attempt_for_file_worker_outcome(
    outcome: ThumbnailJobOutcome<ThumbnailAttempt>,
    spec: ThumbnailSpec,
    request: super::ThumbnailRenderRequest,
) -> ThumbnailAttempt {
    thumbnail_attempt_for_thumbnail_worker_outcome(outcome, spec, request, "file")
}

pub(super) fn thumbnail_attempt_for_thumbnail_worker_outcome(
    outcome: ThumbnailJobOutcome<ThumbnailAttempt>,
    spec: ThumbnailSpec,
    request: super::ThumbnailRenderRequest,
    source: &'static str,
) -> ThumbnailAttempt {
    match outcome {
        ThumbnailJobOutcome::Finished(attempt) => {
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
        ThumbnailJobOutcome::SetupTimedOut => thumbnail_attempt_for_job_outcome(
            ThumbnailJobOutcome::<Result<Vec<u8>, ThumbnailError>>::SetupTimedOut,
            spec,
            request.response_timeout(),
            source,
        ),
        ThumbnailJobOutcome::RenderTimedOut => thumbnail_attempt_for_job_outcome(
            ThumbnailJobOutcome::<Result<Vec<u8>, ThumbnailError>>::RenderTimedOut,
            spec,
            request.response_timeout(),
            source,
        ),
        ThumbnailJobOutcome::Failed => thumbnail_attempt_for_job_outcome(
            ThumbnailJobOutcome::<Result<Vec<u8>, ThumbnailError>>::Failed,
            spec,
            request.response_timeout(),
            source,
        ),
    }
}

/// Decode verdicts become pixels; retryable errors become `TransientFailure`.
pub(super) fn thumbnail_attempt_for_job_outcome(
    outcome: ThumbnailJobOutcome<Result<Vec<u8>, ThumbnailError>>,
    spec: ThumbnailSpec,
    timeout: Duration,
    source: &'static str,
) -> ThumbnailAttempt {
    match outcome {
        ThumbnailJobOutcome::Finished(Ok(pixels)) => ThumbnailAttempt::Bitmap(pixels),
        ThumbnailJobOutcome::Finished(Err(error)) => match &error {
            // A cached placeholder would outlive the condition that deferred this source.
            ThumbnailError::Format(FormatError::Deferred { .. }) => {
                tracing::warn!(
                    ?error,
                    source,
                    "thumbnail source needs a supported feature or key unavailable in this process; reporting transient failure"
                );
                ThumbnailAttempt::TransientFailure
            }
            ThumbnailError::Format(FormatError::Io(_)) => {
                tracing::warn!(
                    ?error,
                    source,
                    "thumbnail source I/O failed mid-decode; reporting transient failure"
                );
                ThumbnailAttempt::TransientFailure
            }
            ThumbnailError::Format(_) => {
                let kind = placeholder_kind_for_error(&error);
                tracing::warn!(
                    ?error,
                    ?kind,
                    source,
                    "thumbnail decode failed; returning placeholder verdict"
                );
                ThumbnailAttempt::Bitmap(placeholder_thumbnail_kind(spec, kind))
            }
            ThumbnailError::Render(_) => {
                tracing::warn!(
                    ?error,
                    source,
                    "thumbnail render failed; reporting transient failure"
                );
                ThumbnailAttempt::TransientFailure
            }
        },
        ThumbnailJobOutcome::SetupTimedOut => {
            tracing::warn!(
                ?timeout,
                source,
                "thumbnail exceeded its end-to-end budget before preparation completed; reporting transient failure"
            );
            ThumbnailAttempt::TransientFailure
        }
        ThumbnailJobOutcome::RenderTimedOut => {
            tracing::warn!(
                ?timeout,
                source,
                "thumbnail render timed out after renderer checkout; reporting transient failure"
            );
            ThumbnailAttempt::TransientFailure
        }
        ThumbnailJobOutcome::Failed => {
            tracing::warn!(
                source,
                "thumbnail worker failed; reporting transient failure"
            );
            ThumbnailAttempt::TransientFailure
        }
    }
}
