//! Test-facing sculpt session API for applying dabs, including cancellable and tipped variants.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::sculpt::kernel::BrushMode;
use crate::sculpt::kernel::test_support::{BrushStroke, DabDose};
use crate::sculpt::tool::SculptTip;

use crate::sculpt::tool::session::{DabOutcome, SculptSession};

impl SculptSession {
    /// Applies a point dab with the ball tip and returns its outcome.
    pub fn apply_dab(&mut self, stroke: BrushStroke, mode: BrushMode) -> DabOutcome {
        self.apply_dab_tipped(stroke, mode, SculptTip::Ball, None)
    }

    /// Applies a point dab with an explicit tip and optional brush axis.
    pub fn apply_dab_tipped(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
    ) -> DabOutcome {
        self.apply_dab_inner(stroke, mode, None, tip, axis, DabDose::FULL_DOSE)
            .unwrap_or_default()
    }

    /// Cancellable variant; `None` means the dab was canceled.
    #[expect(
        clippy::too_many_arguments,
        reason = "The test API mirrors the sculpt dab parameters."
    )]
    pub fn apply_dab_cancellable(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        cancel: &AtomicBool,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
    ) -> Option<DabOutcome> {
        self.apply_dab_inner(stroke, mode, Some(cancel), tip, axis, dose)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The test API mirrors the sculpt dab parameters."
    )]
    fn apply_dab_inner(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        cancel: Option<&AtomicBool>,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
    ) -> Option<DabOutcome> {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return None;
        }
        if let Err(outcome) = self.ensure_stroke_baseline() {
            return Some(outcome);
        }
        let outcome = match cancel {
            Some(cancel) => self
                .session
                .apply_dab_cancellable(stroke, mode, tip, axis, dose, cancel)?,
            None => self.session.apply_dab(stroke, mode, tip, axis, dose),
        };
        Some(self.publish_outcome(outcome))
    }
}
