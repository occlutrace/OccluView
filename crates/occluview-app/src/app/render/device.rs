//! Offscreen device creation and GPU fault handling: failure classification,
//! the terminal latch, the retry backoff, and operator-facing reporting.

use std::time::{Duration, Instant};

use anyhow::{Context, Error, Result};
use eframe::egui;

use occluview_render::{AdapterPolicy, Offscreen, RenderDeadline, RenderError};

use crate::app::state_ui::{AppErrorAction, AppErrorDialog};
use crate::app::SceneContext;

const OFFSCREEN_INITIALIZATION_TIMEOUT: Duration = Duration::from_secs(8);
pub(super) const OFFSCREEN_RETRY_DELAY: Duration = Duration::from_millis(750);

fn terminal_offscreen_render_error(error: &RenderError) -> bool {
    match error {
        RenderError::Surface(_) | RenderError::NoAdapter => true,
        RenderError::ReadbackTimeout { .. } => false,
    }
}

fn retryable_offscreen_render_error(error: &RenderError) -> bool {
    match error {
        RenderError::ReadbackTimeout { .. } => true,
        RenderError::Surface(_) | RenderError::NoAdapter => false,
    }
}

/// Why the offscreen path declined to start a frame.
///
/// Neither arm submitted work, so neither is a `RenderError`: a request
/// skipped inside the backoff is not a device event, and the latch was set
/// by an earlier failure that already reported its own cause.
#[derive(Debug)]
enum OffscreenGate {
    /// An earlier deadline armed a retry backoff that has not elapsed.
    Deferred,
    /// A terminal graphics fault latched the path off.
    Disabled,
}

impl std::fmt::Display for OffscreenGate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Deferred => {
                formatter.write_str("offscreen rendering is waiting out a retry delay")
            }
            Self::Disabled => formatter.write_str(
                "offscreen rendering is disabled after a previous GPU failure",
            ),
        }
    }
}

impl std::error::Error for OffscreenGate {}

impl SceneContext<'_> {
    pub(super) fn ensure_offscreen(&mut self) -> Result<()> {
        if self.render.offscreen_failed {
            // Checked before the availability gate, which the latch also fails:
            // a terminal cause must be reported as terminal.
            return Err(Error::new(OffscreenGate::Disabled));
        }
        if !self.offscreen_available() {
            // A request skipped inside the backoff submitted no frame, so it is
            // not a readback timeout and must not be classified as one.
            return Err(Error::new(OffscreenGate::Deferred));
        }
        if self.render.offscreen.is_none() {
            self.render.offscreen = Some(
                pollster::block_on(Offscreen::new_with_adapter_policy(
                    AdapterPolicy::HardwareThenFallback,
                    RenderDeadline::after(OFFSCREEN_INITIALIZATION_TIMEOUT),
                ))
                .context("initializing offscreen")?,
            );
        }
        Ok(())
    }

    /// Record a failed render: consume the redraw, then latch off or arm the retry
    /// delay; a deferred request keeps the deadline it already has.
    pub(super) fn note_render_failure(&mut self, error: &Error) {
        if let Some(gate) = error
            .chain()
            .find_map(|cause| cause.downcast_ref::<OffscreenGate>())
        {
            self.render.invalidation.consume_redraw();
            if matches!(gate, OffscreenGate::Disabled) {
                self.render.offscreen_failed = true;
                self.render.offscreen_retry_after = None;
            }
            // `Deferred` leaves the existing deadline alone: only a failed
            // attempt arms a new one, so a skipped request cannot starve the
            // path by pushing the wait out on every repaint.
            return;
        }
        if let Some(render_error) = error
            .chain()
            .find_map(|cause| cause.downcast_ref::<RenderError>())
        {
            self.note_offscreen_failure(render_error);
            return;
        }
        // Untyped causes are treated as terminal.
        self.render.invalidation.consume_redraw();
        self.render.offscreen_failed = true;
        self.render.offscreen_retry_after = None;
    }

    pub(super) fn offscreen_available(&self) -> bool {
        if self.render.offscreen_failed {
            return false;
        }
        match self.render.offscreen_retry_after {
            Some(deadline) => Instant::now() >= deadline,
            None => true,
        }
    }

    pub(super) fn note_offscreen_failure(&mut self, error: &RenderError) {
        self.render.invalidation.consume_redraw();
        if terminal_offscreen_render_error(error) {
            self.render.offscreen_failed = true;
            self.render.offscreen_retry_after = None;
            return;
        }
        if retryable_offscreen_render_error(error) {
            self.render.offscreen_retry_after = Some(Instant::now() + OFFSCREEN_RETRY_DELAY);
        }
    }

    /// Clear the latched graphics fault and request a repaint. Only this call clears the latch,
    /// so a new device does not resume drawing by itself.
    pub(in crate::app) fn retry_gpu_after_fault(&mut self, ctx: &egui::Context) {
        self.render.offscreen_failed = false;
        self.render.offscreen_retry_after = None;
        if let Some(live_viewport) = self.render.live_viewport.as_ref() {
            match live_viewport.lock() {
                Ok(mut viewport) => viewport.clear_gpu_fault(),
                Err(error) => {
                    tracing::warn!(?error, "live viewport lock failed while retrying graphics");
                    return;
                }
            }
        }
        tracing::info!("operator asked to resume drawing after a graphics fault");
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("gpu-retry-status")),
        );
        self.render.invalidation.request_redraw();
        ctx.request_repaint();
    }

    /// Surface a GPU error: status line always, dialog only when none is showing.
    pub(in crate::app) fn poll_gpu_errors(&mut self) -> bool {
        let Some(live_viewport) = self.render.live_viewport.as_ref() else {
            return false;
        };
        let error = match live_viewport.lock() {
            Ok(viewport) => viewport.take_gpu_error(),
            Err(e) => {
                tracing::warn!(error = ?e, "live viewport lock failed while polling GPU errors");
                return false;
            }
        };
        let Some(error) = error else {
            return false;
        };
        tracing::error!(gpu_error = %error, "surfacing GPU error to the operator");
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("gpu-failed-status")),
        );
        if self.ui.app_error.is_none() {
            self.ui.app_error = Some(AppErrorDialog {
                title: self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("gpu-failed-title")),
                summary: self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("gpu-failed-summary")),
                details: format!("wgpu uncaptured error\n\n{error}"),
                action: AppErrorAction::RetryGraphics,
            });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offscreen_render_error_is_classified_exactly_once() {
        let variants = [
            RenderError::Surface("x".to_string()),
            RenderError::ReadbackTimeout {
                timeout: Duration::ZERO,
            },
            RenderError::NoAdapter,
        ];
        for error in &variants {
            assert_ne!(
                terminal_offscreen_render_error(error),
                retryable_offscreen_render_error(error),
                "{error:?} must have exactly one classification"
            );
        }
    }
}
