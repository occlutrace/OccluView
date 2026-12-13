//! One decoder queue for every live scene in the workspace.
//!
//! Requests and results carry the scene lifetime that accepted them, so a scene
//! switch cannot redirect an in-flight load. Closing a scene retires its queued
//! work; the active decoder keeps its slot until its thread returns.

use crate::app::workspace::id::SceneKey;
use crate::scene_loading::{DecodedSceneLoad, PendingSceneLoad, SceneLoadMode, SceneLoadRequest};
use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::TryRecvError;

/// Workspace-owned import scheduler. At most one active decoder or parked
/// result exists, so no parse overlaps another.
#[derive(Default)]
pub(crate) struct LoadCoordinator {
    active: Option<PendingSceneLoad>,
    decoded: Option<DecodedSceneLoad>,
    queued: VecDeque<SceneLoadRequest>,
}

/// One poll of the active decoder for `scene_key`.
///
/// The coordinator owns the receiver and the active slot, so the caller cannot
/// observe a half-handed-off result or take another scene's work.
pub(crate) enum DecoderPoll {
    /// No active decoder belongs to the requested scene.
    Idle,
    /// The requested scene's decoder is still running.
    Pending,
    /// The decoder returned, but a newer Replace retired its result.
    Superseded,
    /// A result (including a disconnected receiver) is ready to hand off.
    Decoded(DecodedSceneLoad),
}

/// Copy-only request metadata for the parked result.
#[derive(Clone, Copy)]
pub(crate) struct ParkedLoadMeta {
    pub(crate) mode: SceneLoadMode,
    pub(crate) content_revision_at_request: u64,
    pub(crate) dirty_at_request: bool,
    pub(crate) requested_at: std::time::Instant,
}

impl LoadCoordinator {
    /// Insert `request` in `requested_at` order. A Replace retires only earlier
    /// work for its own scene lifetime. Appends accepted after a Replace stay
    /// behind it so a successful Replace can rebind them to the new lifetime.
    pub(crate) fn enqueue(&mut self, request: SceneLoadRequest) {
        if request.mode == SceneLoadMode::Replace {
            self.supersede_before_replace(request.scene_key, request.requested_at);
        }
        let position = self
            .queued
            .iter()
            .position(|queued| queued.requested_at > request.requested_at)
            .unwrap_or(self.queued.len());
        self.queued.insert(position, request);
    }

    /// A delayed Replace may be confirmed after Appends were accepted while its
    /// guard was open. Retire active, queued, and parked work accepted at or
    /// before `requested_at` for `scene_key`; keep later Appends in request order.
    fn supersede_before_replace(&mut self, scene_key: SceneKey, requested_at: std::time::Instant) {
        if let Some(active) = self.active.as_mut() {
            if active.scene_key == scene_key && active.requested_at <= requested_at {
                active.superseded = true;
            }
        }
        self.queued.retain(|queued| {
            queued.scene_key != scene_key
                || (queued.mode == SceneLoadMode::Append && queued.requested_at > requested_at)
        });
        if self.decoded.as_ref().is_some_and(|decoded| {
            decoded.pending.scene_key == scene_key && decoded.pending.requested_at <= requested_at
        }) {
            self.decoded = None;
        }
    }

    /// Rebind Appends for `old_key` accepted after `requested_at` to `new_key` and
    /// drop every other request for `old_key`; requests for other scenes keep
    /// their positions in the shared queue.
    pub(crate) fn advance_scene_lifetime_after_replace(
        &mut self,
        old_key: SceneKey,
        new_key: SceneKey,
        requested_at: std::time::Instant,
    ) {
        self.queued.retain_mut(|request| {
            if request.scene_key != old_key {
                return true;
            }
            if request.mode == SceneLoadMode::Append && request.requested_at > requested_at {
                request.scene_key = new_key;
                return true;
            }
            false
        });
    }

    /// Put a decoded Replace back ahead of later work when another global modal
    /// currently owns the workspace. This retry does not supersede requests
    /// accepted after that Replace.
    pub(crate) fn requeue_front(&mut self, request: SceneLoadRequest) {
        self.queued.push_front(request);
    }

    /// Invalidate pending work for one target, including a decoded result
    /// waiting behind an Edit checkpoint. The active worker remains in its slot
    /// until it exits, preserving the single-decoder guarantee.
    pub(crate) fn supersede_scene(&mut self, scene_key: SceneKey) {
        if let Some(active) = self.active.as_mut() {
            if active.scene_key == scene_key {
                active.superseded = true;
            }
        }
        self.queued.retain(|request| request.scene_key != scene_key);
        if self
            .decoded
            .as_ref()
            .is_some_and(|decoded| decoded.pending.scene_key == scene_key)
        {
            self.decoded = None;
        }
    }

    /// Take the earliest eligible request, but only when it belongs to `scene_key`.
    /// A blocked Append never blocks another scene and never lets a later
    /// same-scene request overtake it.
    pub(crate) fn take_next_for(
        &mut self,
        scene_key: SceneKey,
        append_blocked_scenes: &[SceneKey],
    ) -> Option<SceneLoadRequest> {
        if self.active.is_some() || self.decoded.is_some() {
            return None;
        }
        let mut earlier_scenes = HashSet::new();
        let eligible_position = self
            .queued
            .iter()
            .enumerate()
            .find_map(|(index, request)| {
                let first_for_scene = earlier_scenes.insert(request.scene_key);
                let append_is_blocked = request.mode == SceneLoadMode::Append
                    && append_blocked_scenes.contains(&request.scene_key);
                (first_for_scene && !append_is_blocked).then_some(index)
            })?;
        if self.queued[eligible_position].scene_key != scene_key {
            return None;
        }
        self.queued.remove(eligible_position)
    }

    /// Whether the one decoder/parked-result slot is occupied.
    pub(crate) fn is_busy(&self) -> bool {
        self.active.is_some() || self.decoded.is_some()
    }

    /// Immutable request metadata for the parked result of `scene_key`, if
    /// any. The receiver and result stay inside the coordinator.
    pub(crate) fn parked_meta_for(&self, scene_key: SceneKey) -> Option<ParkedLoadMeta> {
        let decoded = self.decoded.as_ref()?;
        (decoded.pending.scene_key == scene_key).then_some(ParkedLoadMeta {
            mode: decoded.pending.mode,
            content_revision_at_request: decoded.pending.content_revision_at_request,
            dirty_at_request: decoded.pending.dirty_at_request,
            requested_at: decoded.pending.requested_at,
        })
    }

    pub(crate) fn active_for(&self, scene_key: SceneKey) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.scene_key == scene_key)
    }

    fn take_active_for(&mut self, scene_key: SceneKey) -> Option<PendingSceneLoad> {
        self.active
            .as_ref()
            .is_some_and(|active| active.scene_key == scene_key)
            .then(|| self.active.take())
            .flatten()
    }

    /// Poll the active decoder only when it belongs to `scene_key`. A completed
    /// superseded result releases the slot but is not handed to the caller; the
    /// next eligible request can start after the caller advances the queue.
    pub(crate) fn poll_decoder(&mut self, scene_key: SceneKey) -> DecoderPoll {
        if !self.active_for(scene_key) {
            return DecoderPoll::Idle;
        }
        match self.active.as_ref().map(|active| active.receiver.try_recv()) {
            Some(Err(TryRecvError::Empty)) => DecoderPoll::Pending,
            Some(Ok(result)) => {
                let Some(pending) = self.take_active_for(scene_key) else {
                    return DecoderPoll::Idle;
                };
                if pending.superseded {
                    DecoderPoll::Superseded
                } else {
                    DecoderPoll::Decoded(DecodedSceneLoad { pending, result })
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                let Some(pending) = self.take_active_for(scene_key) else {
                    return DecoderPoll::Idle;
                };
                if pending.superseded {
                    DecoderPoll::Superseded
                } else {
                    DecoderPoll::Decoded(DecodedSceneLoad {
                        pending,
                        result: Err(anyhow::anyhow!(
                            "scene loader stopped before returning a result"
                        )),
                    })
                }
            }
            None => DecoderPoll::Idle,
        }
    }

    pub(crate) fn decoded_for(&self, scene_key: SceneKey) -> bool {
        self.decoded
            .as_ref()
            .is_some_and(|decoded| decoded.pending.scene_key == scene_key)
    }

    pub(crate) fn take_decoded_for(&mut self, scene_key: SceneKey) -> Option<DecodedSceneLoad> {
        self.decoded
            .as_ref()
            .is_some_and(|decoded| decoded.pending.scene_key == scene_key)
            .then(|| self.decoded.take())
            .flatten()
    }

    /// Mark work for dead scene lifetimes. A running decoder keeps its slot until it returns.
    pub(crate) fn reap_retired(&mut self, live_keys: &[SceneKey]) {
        self.queued
            .retain(|request| live_keys.contains(&request.scene_key));
        if self
            .decoded
            .as_ref()
            .is_some_and(|decoded| !live_keys.contains(&decoded.pending.scene_key))
        {
            self.decoded = None;
        }

        let retired_active = self
            .active
            .as_ref()
            .is_some_and(|active| !live_keys.contains(&active.scene_key));
        if !retired_active {
            return;
        }
        if let Some(active) = self.active.as_mut() {
            active.superseded = true;
        }
        let received = self
            .active
            .as_ref()
            .map(|active| active.receiver.try_recv().map(|_| ())); // drop retired results
        match received {
            Some(Ok(()) | Err(TryRecvError::Disconnected)) => self.active = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
    }

    /// A request can only start for the scene owning the earliest eligible item.
    /// Called after `take_next_for` succeeds and the single decoder slot is
    /// still empty.
    pub(crate) fn install_active(&mut self, active: PendingSceneLoad) {
        debug_assert!(self.active.is_none());
        debug_assert!(self.decoded.is_none());
        self.active = Some(active);
    }

    /// Park one decoded result until its target can accept it. The next decoder
    /// stays blocked meanwhile.
    pub(crate) fn park_decoded(&mut self, decoded: DecodedSceneLoad) {
        debug_assert!(self.active.is_none());
        debug_assert!(self.decoded.is_none());
        self.decoded = Some(decoded);
    }

    /// Whether a later Append for `scene_key` is still queued.
    pub(crate) fn has_queued_append_for(&self, scene_key: SceneKey) -> bool {
        self.queued.iter().any(|request| {
            request.scene_key == scene_key && request.mode == SceneLoadMode::Append
        })
    }

    /// Whether queued work exists for one exact scene lifetime.
    pub(crate) fn has_queued_for(&self, scene_key: SceneKey) -> bool {
        self.queued
            .iter()
            .any(|request| request.scene_key == scene_key)
    }

    pub(crate) fn has_work_for(&self, scene_key: SceneKey) -> bool {
        self.active_for(scene_key) || self.decoded_for(scene_key) || self.has_queued_for(scene_key)
    }

    /// Number of queued requests.
    pub(crate) fn queued_len(&self) -> usize {
        self.queued.len()
    }

    /// Test-only access to the active slot.
    #[cfg(test)]
    pub(crate) fn active_for_test(&self) -> Option<&PendingSceneLoad> {
        self.active.as_ref()
    }

    /// Test-only access to the parked slot.
    #[cfg(test)]
    pub(crate) fn decoded_for_test(&self) -> Option<&DecodedSceneLoad> {
        self.decoded.as_ref()
    }

    /// Test-only take of the active slot.
    #[cfg(test)]
    pub(crate) fn take_active_for_test(
        &mut self,
        scene_key: SceneKey,
    ) -> Option<PendingSceneLoad> {
        self.take_active_for(scene_key)
    }

    /// Test-only access to the queue.
    #[cfg(test)]
    pub(crate) fn queued_for_test(&self) -> &VecDeque<SceneLoadRequest> {
        &self.queued
    }
}

#[cfg(test)]
mod tests;
