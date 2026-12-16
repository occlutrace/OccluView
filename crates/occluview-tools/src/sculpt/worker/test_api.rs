//! Test-only helpers on `SculptWorker` for queue, update and completion inspection.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

#[cfg(test)]
use occluview_render::SculptTopologyDelta;

use crate::sculpt::kernel::{BrushMode, BrushStroke, DabDose};
#[cfg(test)]
use crate::sculpt::tool::SculptSession;
use crate::sculpt::tool::SculptTip;

#[cfg(test)]
use super::SculptUpdate;
use super::{SculptCompletion, SculptWorker, SculptWorkerInput};

impl SculptWorker {
    /// Test-only worker that panics on its first command.
    #[cfg(test)]
    pub(super) fn spawn_panicking(session: SculptSession) -> Self {
        let worker = Self::spawn(session);
        worker
            .state
            .panic_on_next_command
            .store(true, Ordering::Release);
        worker
    }

    pub fn try_apply(&self, stroke: BrushStroke, mode: BrushMode) -> bool {
        self.queue
            .push_apply(stroke, mode, SculptTip::Ball, None, DabDose::FULL_DOSE)
    }

    pub fn set_queue_paused_for_tests(&self, paused: bool) {
        self.queue.set_paused_for_tests(paused);
    }

    pub fn take_input_trace_for_tests(&self) -> Vec<SculptWorkerInput> {
        self.state
            .input_trace
            .lock()
            .map_or_else(|_| Vec::new(), |mut trace| std::mem::take(&mut *trace))
    }

    pub fn has_pending_vertex_update(&self) -> bool {
        self.state.full_sync.load(Ordering::Acquire)
            || self
                .state
                .pending_touched
                .try_lock()
                .is_ok_and(|touched| !touched.is_empty())
    }

    pub fn queue_sparse_for_tests(&self, touched: Vec<usize>) {
        self.state.record_touched(touched, Vec::new());
    }

    pub fn has_pending_topology_delta(&self) -> bool {
        self.state
            .topology_deltas
            .try_lock()
            .is_ok_and(|deltas| !deltas.is_empty())
    }

    #[cfg(test)]
    pub(super) fn queue_topology_delta_for_tests(&self, delta: SculptTopologyDelta) {
        self.state.record_topology(delta);
    }

    #[cfg(test)]
    pub(super) fn take_update(&self) -> Option<SculptUpdate> {
        // Non-blocking: a contended backlog stays queued for the next frame.
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return None;
        };
        let Ok(mut pending) = self.state.pending_touched.try_lock() else {
            return None;
        };
        let full_sync = self.state.full_sync.swap(false, Ordering::AcqRel);
        let touched = std::mem::take(&mut *pending);
        (full_sync || !touched.is_empty()).then_some(SculptUpdate { touched, full_sync })
    }

    #[cfg(test)]
    pub(super) fn try_take_topology_delta(&self) -> Result<Option<SculptTopologyDelta>, ()> {
        let _publish = self.state.publish_boundary.try_lock().map_err(|_| ())?;
        let mut deltas = self.state.topology_deltas.try_lock().map_err(|_| ())?;
        Ok(deltas.pop_front())
    }

    #[cfg(test)]
    pub(super) fn take_completion(&self) -> Option<SculptCompletion> {
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return None;
        };
        let completion = self
            .state
            .completions
            .try_lock()
            .ok()
            .and_then(|mut completions| completions.pop_front());
        if completion.is_some() {
            self.state.completion_wake.notify_one();
        }
        completion
    }

    /// Test-only helper: poison the publication boundary lock.
    ///
    /// # Panics
    ///
    /// A helper thread deliberately panics to poison the publication boundary lock;
    /// this method joins it and does not propagate the panic.
    #[allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unwrap_used,
        reason = "Test-support helper compiled for workspace tests."
    )]
    pub fn poison_publication_for_tests(&self) {
        let state = Arc::clone(&self.state);
        drop(
            thread::spawn(move || {
                let _guard = state.publish_boundary.lock().expect("publication lock");
                panic!("poison the sculpt publication boundary");
            })
            .join(),
        );
    }

    #[cfg(test)]
    pub(super) fn wait_until_active(&self, timeout: Duration) -> bool {
        let Ok(state) = self.queue.state.lock() else {
            return false;
        };
        let Ok((_state, _)) = self.queue.wake.wait_timeout_while(state, timeout, |_| {
            !self.queue.active.load(Ordering::Acquire)
        }) else {
            return false;
        };
        self.queue.active.load(Ordering::Acquire)
    }

    pub fn wait_until_idle(&self, timeout: Duration) -> bool {
        let Ok(state) = self.queue.state.lock() else {
            return false;
        };
        let Ok((state, _)) = self.queue.wake.wait_timeout_while(state, timeout, |state| {
            !state.commands.is_empty() || self.queue.active.load(Ordering::Acquire)
        }) else {
            return false;
        };
        state.commands.is_empty() && !self.queue.active.load(Ordering::Acquire)
    }

    pub fn wait_take_completion(&self, timeout: Duration) -> Option<SculptCompletion> {
        let Ok(completions) = self.state.completions.lock() else {
            return None;
        };
        let Ok((completions, _)) =
            self.state
                .completion_wake
                .wait_timeout_while(completions, timeout, |completions| completions.is_empty())
        else {
            return None;
        };
        if completions.is_empty() {
            return None;
        }
        drop(completions);
        let _publish = self.state.publish_boundary.lock().ok()?;
        let mut completions = self.state.completions.lock().ok()?;
        let completion = completions.pop_front();
        if completion.is_some() {
            self.state.completion_wake.notify_one();
        }
        completion
    }
}
