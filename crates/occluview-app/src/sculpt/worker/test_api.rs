use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use occluview_render::SculptTopologyDelta;

use crate::sculpt::kernel::{BrushMode, BrushRayStep, BrushStroke, DabDose};
use crate::sculpt::tool::{SculptSession, SculptTip};

use super::{SculptCompletion, SculptUpdate, SculptWorker, SculptWorkerInput};

impl SculptWorker {
    /// Test-only worker that panics on its first command.
    pub(super) fn spawn_panicking(session: SculptSession) -> Self {
        let worker = Self::spawn(session);
        worker
            .state
            .panic_on_next_command
            .store(true, Ordering::Release);
        worker
    }

    pub(crate) fn try_apply(&self, stroke: BrushStroke, mode: BrushMode) -> bool {
        self.queue
            .push_apply(stroke, mode, SculptTip::Ball, None, DabDose::FULL_DOSE)
    }

    pub(crate) fn set_queue_paused_for_tests(&self, paused: bool) {
        self.queue.set_paused_for_tests(paused);
    }

    pub(crate) fn take_input_trace_for_tests(&self) -> Vec<SculptWorkerInput> {
        self.state
            .input_trace
            .lock()
            .map_or_else(|_| Vec::new(), |mut trace| std::mem::take(&mut *trace))
    }

    pub(crate) fn has_pending_vertex_update(&self) -> bool {
        self.state.full_sync.load(Ordering::Acquire)
            || self
                .state
                .pending_touched
                .try_lock()
                .is_ok_and(|touched| !touched.is_empty())
    }

    pub(crate) fn queue_sparse_for_tests(&self, touched: Vec<usize>) {
        self.state.record_touched(touched, Vec::new());
    }

    pub(crate) fn has_pending_topology_delta(&self) -> bool {
        self.state
            .topology_deltas
            .try_lock()
            .is_ok_and(|deltas| !deltas.is_empty())
    }

    pub(super) fn queue_topology_delta_for_tests(&self, delta: SculptTopologyDelta) {
        self.state.record_topology(delta);
    }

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

    pub(super) fn try_take_topology_delta(&self) -> Result<Option<SculptTopologyDelta>, ()> {
        let _publish = self.state.publish_boundary.try_lock().map_err(|_| ())?;
        let mut deltas = self.state.topology_deltas.try_lock().map_err(|_| ())?;
        Ok(deltas.pop_front())
    }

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

    /// Test-only: poison the publication boundary.
    #[allow(clippy::expect_used)]
    pub(crate) fn poison_publication_for_tests(&self) {
        let state = Arc::clone(&self.state);
        let _ = thread::spawn(move || {
            let _guard = state.publish_boundary.lock().expect("publication lock");
            panic!("poison the sculpt publication boundary");
        })
        .join();
    }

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

    pub(crate) fn wait_until_idle(&self, timeout: Duration) -> bool {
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

    pub(crate) fn wait_take_completion(&self, timeout: Duration) -> Option<SculptCompletion> {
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

pub(super) fn dab() -> BrushStroke {
    BrushStroke {
        center: [0.0, 0.0, 0.0],
        radius_mm: 2.0,
        strength: 1.0,
        view_dir: [0.0, 0.0, -1.0],
    }
}

pub(super) fn ray_step(x: f32, mode: BrushMode, radius_mm: f32, dose: DabDose) -> BrushRayStep {
    BrushRayStep {
        origin: [x, 0.0, 5.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 10.0,
        clip_plane: None,
        radius_mm,
        strength: 0.5,
        mode,
        tip: SculptTip::Ball,
        axis: None,
        hold: dose.hold,
        preserve_skirt: false,
    }
}
