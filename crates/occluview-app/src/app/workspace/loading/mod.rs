//! One decoder queue for every live scene in the workspace.
//!
//! Requests and results carry the scene lifetime that accepted them, so a scene
//! switch cannot redirect an in-flight load.

use crate::app::workspace::id::SceneKey;
use crate::scene_loading::{DecodedSceneLoad, PendingSceneLoad, SceneLoadMode, SceneLoadRequest};
use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::TryRecvError;

/// Workspace-owned import scheduler: at most one active decoder or parked result.
#[derive(Default)]
pub(crate) struct LoadCoordinator {
    active: Option<PendingSceneLoad>,
    decoded: Option<DecodedSceneLoad>,
    queued: VecDeque<SceneLoadRequest>,
}

/// One poll of the active decoder for `scene_key`.
pub(crate) enum DecoderPoll {
    Idle,
    Pending,
    /// The decoder returned, but a newer Replace retired its result.
    Superseded,
    Decoded(DecodedSceneLoad),
}

#[derive(Clone, Copy)]
pub(crate) struct ParkedLoadMeta {
    pub(crate) mode: SceneLoadMode,
    pub(crate) content_revision_at_request: u64,
    pub(crate) dirty_at_request: bool,
    pub(crate) requested_at: std::time::Instant,
}

impl LoadCoordinator {
    /// Insert `request` in `requested_at` order; a Replace retires only earlier work for its scene.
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

    /// Retire active, queued, and parked work at or before `requested_at` for `scene_key`.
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

    /// Rebind later Appends for `old_key` to `new_key`; drop every other `old_key` request.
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

    /// Put a decoded Replace back at the front without superseding later requests.
    pub(crate) fn requeue_front(&mut self, request: SceneLoadRequest) {
        self.queued.push_front(request);
    }

    /// Invalidate pending work for one target; the active worker keeps its slot until it exits.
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

    /// Take the earliest eligible request if it belongs to `scene_key`. A blocked Append
    /// never blocks another scene and never lets a later same-scene request overtake it.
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

        self.active.is_some() || self.decoded.is_some()
    }

    /// Request metadata for the parked result of `scene_key`, if any.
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

    /// Poll the active decoder only when it belongs to `scene_key`. A superseded result releases the slot.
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

    /// Install a request after `take_next_for`; both slots must be empty.
    pub(crate) fn install_active(&mut self, active: PendingSceneLoad) {
        debug_assert!(self.active.is_none());
        debug_assert!(self.decoded.is_none());
        self.active = Some(active);
    }

    /// Park one decoded result; the next decoder stays blocked meanwhile.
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

    pub(crate) fn has_queued_for(&self, scene_key: SceneKey) -> bool {
        self.queued
            .iter()
            .any(|request| request.scene_key == scene_key)
    }

    pub(crate) fn has_work_for(&self, scene_key: SceneKey) -> bool {
        self.active_for(scene_key) || self.decoded_for(scene_key) || self.has_queued_for(scene_key)
    }

    pub(crate) fn queued_len(&self) -> usize {
        self.queued.len()
    }

    #[cfg(test)]
    pub(crate) fn active_for_test(&self) -> Option<&PendingSceneLoad> {
        self.active.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn decoded_for_test(&self) -> Option<&DecodedSceneLoad> {
        self.decoded.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn take_active_for_test(
        &mut self,
        scene_key: SceneKey,
    ) -> Option<PendingSceneLoad> {
        self.take_active_for(scene_key)
    }

    #[cfg(test)]
    pub(crate) fn queued_for_test(&self) -> &VecDeque<SceneLoadRequest> {
        &self.queued
    }
}

#[cfg(test)]
mod tests;
