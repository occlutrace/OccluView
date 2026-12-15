use std::sync::Arc;

use glam::Affine3A;
use occluview_core::{Mesh, SceneMesh};

use super::job::{BridgeSplitJobInput, BridgeSplitJobOutput, BridgeSplitWorker};
use super::state::{BridgeSplitSession, BridgeSplitTarget};

struct BridgeSplitSourceSnapshot {
    mesh: Arc<Mesh>,
    transform: Affine3A,
    target: BridgeSplitTarget,
}

/// Session, source snapshot, and worker for one Bridge Split overlay.
#[derive(Default)]
pub(crate) struct BridgeSplitController {
    session: BridgeSplitSession,
    worker: BridgeSplitWorker,
    source: Option<BridgeSplitSourceSnapshot>,
}

impl BridgeSplitController {
    #[cfg(test)]
    pub(super) fn with_worker(worker: BridgeSplitWorker) -> Self {
        Self {
            session: BridgeSplitSession::default(),
            worker,
            source: None,
        }
    }

    pub(crate) fn session(&self) -> &BridgeSplitSession {
        &self.session
    }

    pub(crate) fn session_mut(&mut self) -> &mut BridgeSplitSession {
        &mut self.session
    }

    #[cfg(test)]
    pub(super) fn worker_mut(&mut self) -> &mut BridgeSplitWorker {
        &mut self.worker
    }

    /// Start a session on `entry` and capture its source snapshot.
    pub(crate) fn start(&mut self, entry: &SceneMesh) {
        let target = BridgeSplitTarget::capture(entry);
        self.worker.cancel();
        self.source = Some(BridgeSplitSourceSnapshot {
            mesh: entry.mesh.clone(),
            transform: entry.transform,
            target,
        });
        self.session.start(target);
    }

    /// Warm the captured source mesh when the session has a warm guard.
    pub(crate) fn warm_source(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        if let (Some(source), Some(guard)) = (self.source.as_ref(), self.session.warm_guard()) {
            self.worker
                .warm_source(Arc::clone(&source.mesh), guard, wake);
        }
    }

    /// Submit the session's current request when `entry` still matches the captured snapshot.
    pub(crate) fn submit_current_request(&mut self, entry: &SceneMesh) -> bool {
        let live_target = BridgeSplitTarget::capture(entry);
        let Some(session_target) = self.session.target() else {
            return false;
        };
        let Some(source) = self.source.as_ref() else {
            return false;
        };
        if live_target != session_target || live_target != source.target {
            return false;
        }
        let Some(guard) = self.session.current_guard() else {
            return false;
        };
        if guard.target != source.target {
            return false;
        }
        let Some(request) = self.session.current_request() else {
            return false;
        };
        let input = BridgeSplitJobInput {
            mesh: Arc::clone(&source.mesh),
            transform: source.transform,
            request,
            guard,
        };
        match self.worker.submit(input) {
            Ok(()) => true,
            Err(error) => self.session.apply_job_output(
                self.session.target(),
                BridgeSplitJobOutput {
                    guard,
                    result: Err(error),
                },
            ),
        }
    }

    /// Apply finished previews and warm-up failures to the session; returns whether it changed.
    pub(crate) fn poll(&mut self, live_target: Option<BridgeSplitTarget>) -> bool {
        let mut changed = false;
        for output in self.worker.poll() {
            changed |= self.session.apply_job_output(live_target, output);
        }
        if let Some(failure) = self.worker.poll_warm_failure() {
            changed |= self.session.apply_warm_failure(
                live_target,
                failure.guard,
                failure.error,
            );
        }
        changed
    }

    /// Drop the source snapshot and queued work; a running job's result is discarded.
    pub(crate) fn cancel(&mut self) {
        self.source = None;
        self.session.cancel();
        self.worker.cancel();
    }
}
