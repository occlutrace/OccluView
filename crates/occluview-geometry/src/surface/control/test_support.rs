//! Test-only checkpoint counting and cancellation for geometry controls.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::{ControlState, GeometryControl};

#[derive(Default)]
struct CheckpointState {
    visited: u64,
    cancel_at: u64,
}

fn checkpoint_states() -> &'static Mutex<HashMap<usize, CheckpointState>> {
    static STATES: OnceLock<Mutex<HashMap<usize, CheckpointState>>> = OnceLock::new();
    STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn key(control: &GeometryControl) -> usize {
    Arc::as_ptr(&control.0) as usize
}

pub(super) fn note_checkpoint(control: &GeometryControl) {
    let mut states = checkpoint_states()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let state = states.entry(key(control)).or_default();
    state.visited = state.visited.saturating_add(1);
    if state.cancel_at != 0 && state.visited >= state.cancel_at {
        control.0.cancel.cancel();
    }
}

impl GeometryControl {
    /// Cancel this control at the `target`-th checkpoint for deterministic tests.
    pub(crate) fn test_cancel_at_checkpoint(&self, target: u64) {
        assert!(target > 0, "checkpoint target must be positive");
        let mut states = checkpoint_states()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = states.entry(key(self)).or_default();
        state.visited = 0;
        state.cancel_at = target;
    }

    /// Number of checkpoints visited by this control in test builds.
    pub(crate) fn test_checkpoint_count(&self) -> u64 {
        checkpoint_states()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key(self))
            .map_or(0, |state| state.visited)
    }
}

impl Drop for ControlState {
    fn drop(&mut self) {
        checkpoint_states()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&(std::ptr::from_ref(self) as usize));
    }
}
