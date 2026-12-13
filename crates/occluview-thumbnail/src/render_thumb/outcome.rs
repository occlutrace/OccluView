use super::fallback::placeholder_kind_for_error;
use super::{ThumbnailError, ThumbnailJobOutcome};
use crate::placeholder::{placeholder_thumbnail, placeholder_thumbnail_kind};
use occluview_formats::FormatError;
use occluview_render::ThumbnailSpec;
use std::time::{Duration, Instant};

/// Result of one thumbnail request.
///
/// `Bitmap` is a verdict Explorer may cache. `TransientFailure` must become a
/// failure `HRESULT`, because Explorer keeps any returned bitmap until the file
/// changes. Only verdicts that will reproduce on every future attempt may
/// become pixels.
#[derive(Debug, Eq, PartialEq)]
pub enum ThumbnailAttempt {
    /// Pixels the shell may cache: a real render or a deterministic placeholder.
    Bitmap(Vec<u8>),
    /// No verdict inside the caller's budget, so the COM layer answers with a
    /// failure `HRESULT`.
    TransientFailure,
}

impl ThumbnailAttempt {
    /// Collapse to pixels, substituting the deterministic placeholder for a
    /// transient failure. This is the freedesktop-thumbnailer contract (the CLI
    /// must always emit a PNG) and the pre-cache-aware compatibility behavior of
    /// the `*_or_placeholder` entry points.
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
                    ?request.response_timeout,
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

/// Decode verdicts become pixels. Anything a retry could plausibly fix, such
/// as a GPU fault or a mid-decode I/O error, becomes `TransientFailure`.
pub(super) fn thumbnail_attempt_for_job_outcome(
    outcome: ThumbnailJobOutcome<Result<Vec<u8>, ThumbnailError>>,
    spec: ThumbnailSpec,
    timeout: Duration,
    source: &'static str,
) -> ThumbnailAttempt {
    match outcome {
        ThumbnailJobOutcome::Finished(Ok(pixels)) => ThumbnailAttempt::Bitmap(pixels),
        ThumbnailJobOutcome::Finished(Err(error)) => match &error {
            // Deferred depends on this process's supported formats or keys, so
            // a cached placeholder would outlive the condition.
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
