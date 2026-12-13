use eframe::egui;

use crate::app::SceneContext;

impl SceneContext<'_> {
    /// Deliver `outcome` as a completed job from the current pair.
    #[cfg(test)]
    pub(in crate::app) fn land_fit_for_tests(
        &mut self,
        outcome: crate::align::align_worker::AlignOutcome,
    ) {
        self.tools.align.pending_fit = self.current_fit_key();
        let worker = self.align_worker_mut();
        worker.publish_for_tests(worker.generation(), outcome);
        self.drain_align_worker(&egui::Context::default());
    }

    #[cfg(test)]
    pub(in crate::app) fn mark_fitted_for_tests(&mut self) {
        self.tools.align.fitted =
            self.current_fit_key()
                .map(|key| crate::align::align_state::FittedAlignment {
                    key,
                    confidence: occluview_align::Confidence::Weak,
                });
    }
}
