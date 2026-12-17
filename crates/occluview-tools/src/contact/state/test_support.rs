//! Test-only helpers on the production `ContactState` type.

use super::{ContactRequest, ContactState};
use crate::contact::worker::ContactWorker;

impl ContactState {
    /// Whether a test status override is active.
    pub fn has_status_override(&self) -> bool {
        self.flags.contains(super::ContactFlags::OVERRIDE_ACTIVE)
    }

    /// Request currently in flight, if any.
    pub fn pending_request(&self) -> Option<ContactRequest> {
        self.in_flight
    }

    /// Install a worker with deterministic test behavior.
    pub fn install_worker_for_tests(&mut self, worker: ContactWorker) {
        self.worker = Some(worker);
    }
}
