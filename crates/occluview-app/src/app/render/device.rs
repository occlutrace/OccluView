//! Offscreen device creation and GPU fault handling: failure classification,
//! the terminal latch, the retry backoff, and operator-facing reporting.

use std::time::{Duration, Instant};

use anyhow::{Context, Error, Result};
use eframe::egui;

use occluview_render::{AdapterPolicy, Offscreen, RenderDeadline, RenderError};

use crate::app::SceneContext;
use crate::app::state_ui::{AppErrorAction, AppErrorDialog};
use crate::i18n::message_id;

const OFFSCREEN_INITIALIZATION_TIMEOUT: Duration = Duration::from_secs(8);

/// Wait before retrying the offscreen path after a readback timeout.
pub(super) const OFFSCREEN_RETRY_DELAY: Duration = Duration::from_millis(750);

fn terminal_offscreen_render_error(error: &RenderError) -> bool {
    match error {
        RenderError::Surface(_) | RenderError::NoAdapter => true,
        RenderError::ReadbackTimeout { .. } => false,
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
            Self::Disabled => {
                formatter.write_str("offscreen rendering is disabled after a previous GPU failure")
            }
        }
    }
}

impl std::error::Error for OffscreenGate {}

impl SceneContext<'_> {
    fn latch_offscreen_failure(&mut self) {
        self.render.offscreen_failed = true;
        self.render.offscreen_retry_after = None;
    }

    /// Create the offscreen renderer on first use or return the gate that blocks the frame.
    pub(super) fn ensure_offscreen(&mut self) -> Result<()> {
        if self.render.offscreen_failed {
            // Checked before the availability gate, which the latch also fails:
            // A terminal cause must be reported as terminal.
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

    /// Record a failed render: latch off or arm the retry delay; a deferred
    /// request keeps the deadline it already has. The caller owns whether a
    /// pending viewport redraw is consumed.
    pub(super) fn note_render_failure(&mut self, error: &Error) {
        if let Some(gate) = error
            .chain()
            .find_map(|cause| cause.downcast_ref::<OffscreenGate>())
        {
            if matches!(gate, OffscreenGate::Disabled) {
                self.latch_offscreen_failure();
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
        self.latch_offscreen_failure();
    }

    /// Whether the offscreen path may start a frame now.
    pub(in crate::app) fn offscreen_available(&self) -> bool {
        if self.render.offscreen_failed {
            return false;
        }
        match self.render.offscreen_retry_after {
            Some(deadline) => Instant::now() >= deadline,
            None => true,
        }
    }

    /// Wake the UI when an armed offscreen retry deadline elapses.
    pub(in crate::app) fn request_offscreen_retry_wake(&self, ctx: &egui::Context) {
        let Some(deadline) = self.render.offscreen_retry_after else {
            return;
        };
        // An elapsed deadline still needs one frame to run the retry.
        ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
    }

    /// Latch a terminal failure or arm the retry delay; the caller owns whether
    /// a pending viewport redraw is consumed.
    pub(super) fn note_offscreen_failure(&mut self, error: &RenderError) {
        if terminal_offscreen_render_error(error) {
            self.latch_offscreen_failure();
            return;
        }
        self.render.offscreen_retry_after = Some(Instant::now() + OFFSCREEN_RETRY_DELAY);
    }

    /// Clear the latched graphics fault and request a repaint. Only this call clears the latch,
    /// so a new device does not resume drawing by itself.
    pub(in crate::app) fn retry_gpu_after_fault(&mut self, ctx: &egui::Context) {
        self.render.offscreen_failed = false;
        self.render.offscreen_retry_after = None;
        self.render.unreported_fault = None;
        if let Some(offscreen) = self.render.offscreen.as_ref() {
            offscreen.renderer().clear_gpu_fault();
        }
        if let Some(live_viewport) = self.render.live_viewport.as_ref() {
            match live_viewport.lock() {
                Ok(mut viewport) => viewport.clear_gpu_fault(),
                Err(error) => {
                    tracing::warn!(?error, "live viewport lock failed while retrying graphics");
                }
            }
        }
        tracing::info!("operator asked to resume drawing after a graphics fault");
        self.scene_ui.status_message = Some(self.ui.locale.tr(message_id!("gpu-retry-status")));
        self.render.invalidation.scene_geometry_changed();
        ctx.request_repaint();
    }

    /// Surface a GPU error in the recovery dialog, deferring it while another error dialog is open.
    pub(in crate::app) fn poll_gpu_errors(&mut self) -> bool {
        if self.ui.app_error.is_some() {
            return false;
        }
        if self.show_unreported_fault() {
            return true;
        }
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
        self.scene_ui.status_message = Some(self.ui.locale.tr(message_id!("gpu-failed-status")));
        self.ui.app_error = Some(AppErrorDialog {
            title: self.ui.locale.tr(message_id!("gpu-failed-title")),
            summary: self.ui.locale.tr(message_id!("gpu-failed-summary")),
            details: format!(
                "{}\n\n{error}",
                self.ui.locale.tr(message_id!("gpu-failed-details-heading"))
            ),
            action: AppErrorAction::RetryGraphics,
        });
        true
    }
}
