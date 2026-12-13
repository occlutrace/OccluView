use eframe::egui;

use crate::app::SceneContext;

impl SceneContext<'_> {
    /// Deliver `outcome` as the result of a job submitted from the pair as it
    /// stands now.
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

    /// Declare the pair fitted where it stands, the way a landed Best fit does.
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
