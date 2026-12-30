//! Shared sculpt worker state, display shadow, pick cache and pending updates.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock, TryLockError};

use occluview_core::{LivePickTree, Mesh, Vertex};
use occluview_render::SculptTopologyDelta;

use super::{
    MAX_PENDING_COMPLETIONS, MAX_PENDING_TOUCHED_VERTICES, SculptCompletion, SculptFailure,
    SculptOutputError, SculptUpdate, record_failure,
};

/// Number of vertex indices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

pub(super) struct SculptPickState {
    pub(super) mesh: Arc<Mesh>,
    pub(super) shadow: Arc<RwLock<Vec<Vertex>>>,
    /// Follows `shadow` and `indices`; `None` only for a mesh without triangles.
    pub(super) tree: Option<LivePickTree>,
    pub(super) dirty_triangles: Vec<usize>,
    pub(super) indices: Vec<u32>,
}

pub(super) struct WorkerState {
    pub(super) shadow: Arc<RwLock<Vec<Vertex>>>,
    pub(super) pick: Arc<RwLock<SculptPickState>>,
    pub(super) pending_touched: Mutex<Vec<usize>>,
    pub(super) full_sync: AtomicBool,
    /// Ordered local topology publications; base counts chain.
    pub(super) topology_deltas: Mutex<VecDeque<SculptTopologyDelta>>,
    pub(super) completions: Mutex<VecDeque<SculptCompletion>>,
    /// Serializes publication and draining of geometry updates and completions.
    pub(super) publish_boundary: Mutex<()>,
    /// Odd while a geometry update is open.
    pub(super) geometry_revision: AtomicU64,
    /// Advances only when stroke geometry changes; the commit fence.
    pub(super) content_revision: AtomicU64,
    pub(super) geometry_dirty: AtomicBool,
    pub(super) completion_wake: Condvar,
    pub(super) stopping: AtomicBool,
    /// Set by the worker's first failure and never cleared: `take_error` empties `error` from
    /// another thread, and the worker must stop all the same.
    pub(super) failed: AtomicBool,
    pub(super) error: Arc<Mutex<Option<SculptFailure>>>,
}

/// Drained topology deltas, completions and the pending update, in that order.
pub type SculptOutputSnapshot = (
    VecDeque<SculptTopologyDelta>,
    VecDeque<SculptCompletion>,
    Option<SculptUpdate>,
);

/// Ordered vertex and face updates with every new triangle slot covered.
fn delta_updates_are_valid(delta: &SculptTopologyDelta) -> bool {
    if !delta.base_index_count.is_multiple_of(TRIANGLE_VERTICES)
        || !delta.live_index_count.is_multiple_of(TRIANGLE_VERTICES)
        || delta
            .updated_vertices
            .windows(2)
            .any(|pair| pair[0].vertex >= pair[1].vertex)
        || delta
            .updated_vertices
            .iter()
            .any(|update| update.vertex as usize >= delta.base_vertex_count)
        || delta
            .face_updates
            .windows(2)
            .any(|pair| pair[0].triangle >= pair[1].triangle)
    {
        return false;
    }
    let base_triangles = delta.base_index_count / TRIANGLE_VERTICES;
    let live_triangles = delta.live_index_count / TRIANGLE_VERTICES;
    (base_triangles..live_triangles).all(|triangle| {
        u32::try_from(triangle).is_ok_and(|triangle| {
            delta
                .face_updates
                .binary_search_by_key(&triangle, |update| update.triangle)
                .is_ok()
        })
    })
}

impl WorkerState {
    pub(super) fn begin_geometry_update(&self) {
        self.geometry_revision.fetch_add(1, Ordering::AcqRel);
    }

    pub(super) fn finish_geometry_update(&self) {
        self.geometry_revision.fetch_add(1, Ordering::Release);
    }

    /// Call under the publish boundary.
    fn mark_content_changed(&self) {
        self.content_revision.fetch_add(1, Ordering::AcqRel);
        self.geometry_dirty.store(true, Ordering::Release);
    }

    pub(super) fn reset_pick_geometry(&self, mesh: Arc<Mesh>, indices: Vec<u32>) {
        match self.pick.write() {
            Ok(mut pick) => {
                let pick = &mut *pick;
                let installed = pick
                    .tree
                    .as_mut()
                    .is_some_and(|tree| tree.install(&mesh, &indices, &mut pick.dirty_triangles));
                if !installed {
                    pick.tree = LivePickTree::new(&mesh);
                }
                pick.mesh = mesh;
                pick.indices = indices;
                pick.dirty_triangles.clear();
            }
            Err(_) => self.set_error(SculptFailure::WorkerStatePoisoned),
        }
    }

    pub(super) fn record_topology(&self, delta: SculptTopologyDelta) {
        let Ok(_publish) = self.publish_boundary.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        let Ok(mut pick) = self.pick.write() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        if pick.indices.len() != delta.base_index_count {
            self.set_error(SculptFailure::ShadowShapeMismatch);
            return;
        }
        for update in &delta.face_updates {
            let Some(start) = (update.triangle as usize).checked_mul(TRIANGLE_VERTICES) else {
                self.set_error(SculptFailure::ShadowShapeMismatch);
                return;
            };
            let Some(end) = start.checked_add(TRIANGLE_VERTICES) else {
                self.set_error(SculptFailure::ShadowShapeMismatch);
                return;
            };
            if end > delta.live_index_count {
                self.set_error(SculptFailure::ShadowShapeMismatch);
                return;
            }
        }
        let Ok(shadow) = pick.shadow.read() else {
            self.set_error(SculptFailure::ShadowPoisoned);
            return;
        };
        let shadow_len = shadow.len();
        drop(shadow);
        if delta
            .base_vertex_count
            .checked_add(delta.appended_vertices.len())
            != Some(shadow_len)
            || !delta_updates_are_valid(&delta)
        {
            self.set_error(SculptFailure::ShadowShapeMismatch);
            return;
        }
        // Only the incoming rows need a check: every stored index was checked when it was
        // stored and the shadow only grows, so a scan of the whole list would be wasted work.
        if delta
            .face_updates
            .iter()
            .flat_map(|update| update.indices.iter())
            .any(|&index| index as usize >= shadow_len)
            || (delta.live_index_count > pick.indices.len() && shadow_len == 0)
        {
            self.set_error(SculptFailure::InvalidVertexIndex);
            return;
        }
        pick.indices.resize(delta.live_index_count, 0);
        for update in &delta.face_updates {
            let start = update.triangle as usize * TRIANGLE_VERTICES;
            pick.indices[start..start + TRIANGLE_VERTICES].copy_from_slice(&update.indices);
        }
        pick.dirty_triangles
            .extend(delta.dirty_triangles.iter().copied());
        pick.dirty_triangles.extend(
            delta
                .face_updates
                .iter()
                .map(|update| update.triangle as usize),
        );
        if let Err(failure) = Self::refit_pick_tree(&mut pick) {
            self.set_error(failure);
            return;
        }
        let Ok(mut topology_deltas) = self.topology_deltas.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        topology_deltas.push_back(delta);
        self.mark_content_changed();
    }

    /// Queue touched vertex ids and dirty pick triangles; a touched overflow forces a full sync.
    pub(super) fn record_touched(&self, touched: Vec<usize>, dirty_triangles: Vec<usize>) {
        let Ok(_publish) = self.publish_boundary.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        let Ok(mut pick) = self.pick.write() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        let Ok(shadow) = pick.shadow.read() else {
            self.set_error(SculptFailure::ShadowPoisoned);
            return;
        };
        let shadow_len = shadow.len();
        drop(shadow);
        if shadow_len < pick.mesh.vertices().len() {
            self.set_error(SculptFailure::ShadowShapeMismatch);
            return;
        }
        if touched.iter().any(|&vertex| vertex >= shadow_len) {
            self.set_error(SculptFailure::InvalidVertexIndex);
            return;
        }
        // Only a validated update is queued for the frame thread.
        if !touched.is_empty() {
            if !self.full_sync.load(Ordering::Acquire) {
                let Ok(mut pending) = self.pending_touched.lock() else {
                    self.set_error(SculptFailure::WorkerStatePoisoned);
                    return;
                };
                pending.extend(touched);
                if pending.len() > MAX_PENDING_TOUCHED_VERTICES {
                    pending.clear();
                    self.full_sync.store(true, Ordering::Release);
                }
            }
            self.mark_content_changed();
        }
        pick.dirty_triangles.extend(dirty_triangles);
        if let Err(failure) = Self::refit_pick_tree(&mut pick) {
            self.set_error(failure);
        }
    }

    /// Bring the pick tree up to date with the changed triangles; what stays listed afterwards
    /// is appended geometry the tree tests one by one.
    fn refit_pick_tree(pick: &mut SculptPickState) -> Result<(), SculptFailure> {
        let shadow = pick
            .shadow
            .read()
            .map_err(|_| SculptFailure::ShadowPoisoned)?;
        if let Some(tree) = pick.tree.as_mut() {
            tree.absorb(&shadow, &pick.indices, &mut pick.dirty_triangles);
        }
        Ok(())
    }

    /// Block while the completion buffer is full; `false` when stopping or a lock is poisoned.
    pub(super) fn push_completion(&self, completion: SculptCompletion) -> bool {
        let Ok(mut completions) = self.completions.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return false;
        };
        while completions.len() >= MAX_PENDING_COMPLETIONS && !self.stopping.load(Ordering::Acquire)
        {
            completions = if let Ok(completions) = self.completion_wake.wait(completions) {
                completions
            } else {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return false;
            };
        }
        if self.stopping.load(Ordering::Acquire) {
            return false;
        }
        // Release the completion lock before the publish boundary, or a backlog can deadlock.
        drop(completions);
        let Ok(_publish) = self.publish_boundary.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return false;
        };
        let Ok(mut completions) = self.completions.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return false;
        };
        if self.stopping.load(Ordering::Acquire) || completions.len() >= MAX_PENDING_COMPLETIONS {
            return false;
        }
        completions.push_back(completion);
        self.completion_wake.notify_all();
        true
    }

    pub(super) fn set_error(&self, failure: SculptFailure) {
        self.failed.store(true, Ordering::Release);
        record_failure(&self.error, failure);
    }

    pub(super) fn has_error(&self) -> bool {
        self.failed.load(Ordering::Acquire)
            || match self.error.lock() {
                Ok(error) => error.is_some(),
                Err(poisoned) => poisoned.into_inner().is_some(),
            }
    }

    /// Re-queue an unapplied update; a busy lock marks the next drain as a full sync.
    pub(super) fn restore_update(&self, update: SculptUpdate) {
        let _publish = match self.publish_boundary.try_lock() {
            Ok(publish) => publish,
            Err(TryLockError::WouldBlock) => {
                self.full_sync.store(true, Ordering::Release);
                return;
            }
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return;
            }
        };
        if update.full_sync {
            self.full_sync.store(true, Ordering::Release);
            return;
        }
        if update.touched.is_empty() {
            return;
        }
        let mut pending = match self.pending_touched.try_lock() {
            Ok(pending) => pending,
            Err(TryLockError::WouldBlock) => {
                self.full_sync.store(true, Ordering::Release);
                return;
            }
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return;
            }
        };
        pending.extend(update.touched);
        if pending.len() > MAX_PENDING_TOUCHED_VERTICES {
            pending.clear();
            self.full_sync.store(true, Ordering::Release);
        }
    }

    pub(super) fn request_full_sync(&self) {
        self.full_sync.store(true, Ordering::Release);
    }

    fn try_lock_output<'a, T>(
        &self,
        slot: &'a Mutex<T>,
    ) -> Result<std::sync::MutexGuard<'a, T>, SculptOutputError> {
        match slot.try_lock() {
            Ok(guard) => Ok(guard),
            Err(TryLockError::WouldBlock) => Err(SculptOutputError::Busy),
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                Err(SculptOutputError::Unavailable)
            }
        }
    }

    /// Non-blocking drain of all output queues; `Err` when a lock is busy or poisoned.
    pub(super) fn take_ordered_outputs(&self) -> Result<SculptOutputSnapshot, SculptOutputError> {
        let _publish = self.try_lock_output(&self.publish_boundary)?;
        let mut topology_deltas = self.try_lock_output(&self.topology_deltas)?;
        let mut completions = self.try_lock_output(&self.completions)?;
        let mut pending = self.try_lock_output(&self.pending_touched)?;
        let topology_deltas = std::mem::take(&mut *topology_deltas);
        let completions = std::mem::take(&mut *completions);
        let full_sync = self.full_sync.swap(false, Ordering::AcqRel);
        let touched = std::mem::take(&mut *pending);
        self.completion_wake.notify_all();
        let update =
            (full_sync || !touched.is_empty()).then_some(SculptUpdate { touched, full_sync });
        Ok((topology_deltas, completions, update))
    }
}
