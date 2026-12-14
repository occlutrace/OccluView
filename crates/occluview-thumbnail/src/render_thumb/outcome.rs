use std::time::Instant;

use occluview_formats::FormatError;
use occluview_render::ThumbnailSpec;

use crate::placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind};

use super::fallback::placeholder_kind_for_error;
use super::{ThumbnailError, ThumbnailJobOutcome};

/// Result of one thumbnail request. `TransientFailure` must be reported as a failed
/// request and must not enter a cache; [`ThumbnailAttempt::into_pixels_or_placeholder`]
/// turns it into a one-off fallback image for display.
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

/// Map a finished or failed worker job to an attempt. A `Finished` result that arrives
/// after `request`'s response deadline, a timeout, and a worker failure all report
/// `TransientFailure`; `source` labels the warning.
pub(super) fn thumbnail_attempt_for_worker_outcome(
    outcome: ThumbnailJobOutcome<ThumbnailAttempt>,
    request: super::ThumbnailRenderRequest,
    source: &'static str,
) -> ThumbnailAttempt {
    let timeout = request.response_timeout();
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

/// A successful decode becomes `Bitmap`. A reproducible format error becomes a placeholder
/// bitmap carrying its kind badge; a deferred source, an I/O error during decode, and a
/// render error become `TransientFailure`.
pub(super) fn thumbnail_attempt_for_job_result(
    result: Result<Vec<u8>, ThumbnailError>,
    spec: ThumbnailSpec,
    source: &'static str,
) -> ThumbnailAttempt {
    match result {
        Ok(pixels) => ThumbnailAttempt::Bitmap(pixels),
        Err(error) => match &error {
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
    }
}
