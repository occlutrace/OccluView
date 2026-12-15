//! Sculpt tool arming, queued presses, background session preparation and the
//! stroke input buffer.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, RwLock};
use std::thread;

use eframe::egui;
use glam::Affine3A;
use occluview_core::{Scene, SceneMesh, SceneMeshId};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::PreparedSceneTopology;

use crate::sculpt::kernel::{BrushRayStep, BrushSession};
#[cfg(test)]
use crate::sculpt::kernel::{BrushMode, BrushStroke, DabDose};
use crate::sculpt::worker::SculptWorker;

mod catalog;
mod scale;
mod session;
pub(crate) use catalog::{SculptTip, SculptToolKind};
pub(crate) use scale::{mean_uniform_scale, uniform_scale_factor};
pub(crate) use session::{DabFailure, DabOutcome, SculptSession};

/// Seconds between repeated dabs while the pointer is held still.
pub(crate) const HOLD_DAB_INTERVAL_SEC: f32 = 0.03;
/// Refused pointer samples retained for replay during one stroke.
const MAX_RETAINED_SCULPT_SAMPLES: usize = 64;
/// Presses kept while no session exists; further presses are refused.
const MAX_PENDING_SCULPT_PRESSES: usize = 64;

/// Input, background session and pending work for the sculpt brush.
#[derive(Default)]
pub(crate) struct SculptTool {
    pub(crate) armed: Option<SculptToolKind>,
    /// Background kernel kept alive across strokes on the same layer.
    pub(crate) worker: Option<SculptWorker>,
    pub(crate) stroke: Option<StrokeState>,
    /// Presses waiting for a session, in pointer order.
    pub(crate) pending_presses: VecDeque<PendingSculptPress>,
    /// A finish was requested while the worker was busy; completed after it drains.
    pub(crate) finish_requested: bool,
    /// The last finish could not queue its stroke; retried on the next frame.
    pub(crate) finish_retry: bool,
    /// Pending undo or redo: `Some(true)` is redo; waits for sculpt to finish.
    pub(crate) pending_history: Option<bool>,
    pub(crate) pointer_modifiers: egui::Modifiers,
    pending_preparation: Option<PendingSculptPreparation>,
    retired_preparations: Vec<thread::JoinHandle<()>>,
}

/// Pointer press queued until its layer session and worker are ready.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PendingSculptPress {
    pub(crate) layer_id: SceneMeshId,
    pub(crate) topology_id: u64,
    pub(crate) world_to_local: Affine3A,
    /// Mesh-local millimeters per world millimeter.
    pub(crate) local_per_world: f32,
    pub(crate) press_pointer: [f32; 2],
    pub(crate) latest_pointer: [f32; 2],
    pub(crate) start_step: BrushRayStep,
    pub(crate) latest_step: BrushRayStep,
    pub(crate) moved: bool,
    /// Start a fresh kernel path at the latest sample without closing history.
    pub(crate) break_before_latest: bool,
    pub(crate) released: bool,
}

struct PendingSculptPreparation {
    layer_id: SceneMeshId,
    topology_id: u64,
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<Result<SculptSession, String>>,
    thread: thread::JoinHandle<()>,
}

/// Whether a layer is a visible triangle mesh.
pub(crate) fn is_sculptable(entry: &SceneMesh) -> bool {
    entry.visible && !entry.mesh.is_point_cloud() && entry.mesh.triangle_count() > 0
}

impl SculptTool {
    pub(crate) fn toggle(&mut self, kind: SculptToolKind) {
        self.stroke = None;
        self.pending_presses.clear();
        self.armed = if self.armed == Some(kind) {
            None
        } else {
            Some(kind)
        };
    }

    pub(crate) fn disarm(&mut self) {
        self.armed = None;
        self.invalidate_session();
    }

    /// Drop the stroke, worker session and pending work; the next press prepares again.
    pub(crate) fn invalidate_session(&mut self) {
        self.stroke = None;
        self.pending_presses.clear();
        self.worker = None;
        self.finish_requested = false;
        self.finish_retry = false;
        self.pending_history = None;
        self.cancel_pending_preparation();
    }

    pub(crate) fn session_matches(&self, layer_id: SceneMeshId, topology_id: u64) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| worker.layer_id == layer_id && worker.topology_id == topology_id)
    }

    pub(crate) fn pending_matches(&self, layer_id: SceneMeshId, topology_id: u64) -> bool {
        self.pending_preparation.as_ref().is_some_and(|pending| {
            pending.layer_id == layer_id && pending.topology_id == topology_id
        })
    }

    pub(crate) fn worker_has_pending_work(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| !worker.is_quiescent())
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.stroke.is_some()
            || !self.pending_presses.is_empty()
            || self.pending_preparation.is_some()
            || self.worker_has_pending_work()
            || self.finish_requested
            || self.finish_retry
            || self.pending_history.is_some()
    }

    pub(crate) fn preparation_in_progress(&self) -> bool {
        self.pending_preparation.is_some() || !self.retired_preparations.is_empty()
    }

    pub(crate) fn queue_pending_press(&mut self, press: PendingSculptPress) -> bool {
        if self.pending_presses.len() >= MAX_PENDING_SCULPT_PRESSES {
            return false;
        }
        self.pending_presses.push_back(press);
        true
    }

    /// Prepare a session for one layer. `true` only when a session for the same
    /// layer and topology is already ready. `false` when preparation was queued
    /// or refused, or an earlier preparation thread is still winding down.
    pub(crate) fn queue_preparation(&mut self, scene: Arc<Scene>, index: usize) -> bool {
        self.reap_finished_preparations();
        let Some(entry) = scene.meshes().get(index) else {
            return false;
        };
        if !is_sculptable(entry) {
            return false;
        }
        // A scalar brush radius needs a rigid or uniform-scale transform.
        if uniform_scale_factor(&entry.transform).is_none() {
            return false;
        }
        let layer_id = entry.id();
        let topology_id = entry.mesh.topology_id();
        if self.session_matches(layer_id, topology_id)
            || self.pending_matches(layer_id, topology_id)
        {
            return self.session_matches(layer_id, topology_id);
        }

        self.cancel_pending_preparation();
        // A cancelled worker may still be in a non-cancellable phase.
        if !self.retired_preparations.is_empty() {
            return false;
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);

        // An `Arc<Scene>` here would conflict with in-place scene edits.
        let mesh = entry.mesh.clone();
        let transform = entry.transform;
        drop(scene);

        let spawned = thread::Builder::new()
            .name("occluview-sculpt-prepare".to_string())
            .spawn(move || {
                if worker_cancel.load(Ordering::Relaxed) {
                    return;
                }
                // The BVH build cannot be interrupted.
                if !worker_cancel.load(Ordering::Relaxed) {
                    mesh.warm_bvh();
                }
                let prepared = {
                    let buffers = mesh_edit_buffers_from_mesh(&mesh);
                    BrushSession::prepare(&buffers).map_err(|error| error.to_string())
                };
                let result = prepared.map(move |session| {
                    let scale = uniform_scale_factor(&transform).unwrap_or(1.0);
                    let shadow = Arc::new(RwLock::new(mesh.vertices().to_vec()));
                    let topology = PreparedSceneTopology::from_mesh(&mesh);
                    SculptSession {
                        layer_id,
                        topology_id,
                        session,
                        base_mesh: mesh,
                        shadow,
                        topology,
                        world_to_local: transform.inverse(),
                        local_per_world: 1.0 / scale,
                        dirty_stroke: false,
                        topology_dirty_stroke: false,
                        stroke_start_mesh: None,
                    }
                });
                if !worker_cancel.load(Ordering::Relaxed) {
                    let _ = sender.send(result);
                }
            });
        let Ok(thread) = spawned else {
            return false;
        };
        self.pending_preparation = Some(PendingSculptPreparation {
            layer_id,
            topology_id,
            cancel,
            receiver,
            thread,
        });
        false
    }

    pub(crate) fn poll_preparation(&mut self) -> Option<Result<SculptSession, String>> {
        self.reap_finished_preparations();
        let pending = self.pending_preparation.take()?;
        match pending.receiver.try_recv() {
            Ok(result) => {
                let _ = pending.thread.join();
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.pending_preparation = Some(pending);
                None
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                let _ = pending.thread.join();
                Some(Err(
                    "sculpt preparation worker stopped unexpectedly".to_string()
                ))
            }
        }
    }

    fn cancel_pending_preparation(&mut self) {
        if let Some(pending) = self.pending_preparation.take() {
            pending.cancel.store(true, Ordering::Relaxed);
            self.retired_preparations.push(pending.thread);
        }
        self.reap_finished_preparations();
    }

    fn reap_finished_preparations(&mut self) {
        let mut active = Vec::with_capacity(self.retired_preparations.len());
        for worker in self.retired_preparations.drain(..) {
            if worker.is_finished() {
                let _ = worker.join();
            } else {
                active.push(worker);
            }
        }
        self.retired_preparations = active;
    }
}

impl Drop for SculptTool {
    fn drop(&mut self) {
        self.cancel_pending_preparation();
        for worker in self.retired_preparations.drain(..) {
            let _ = worker.join();
        }
    }
}

/// One open drag: the last accepted ray and any retained input.
pub(crate) struct StrokeState {
    pub(crate) layer_id: SceneMeshId,
    /// Pointer of the last sample the worker accepted.
    pub(crate) last_pointer: [f32; 2],
    /// Pointer of the last sample retained or accepted.
    pub(crate) input_pointer: [f32; 2],
    pub(crate) last_ray: Option<BrushRayStep>,
    pub(crate) hold_seconds: f32,
    pub(crate) path_break_pending: bool,
    pub(crate) release_pending: bool,
    pub(crate) retained_samples: VecDeque<RetainedSculptSample>,
}

/// One refused pointer sample retained for replay.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RetainedSculptSample {
    pub(crate) step: BrushRayStep,
    pub(crate) pointer: [f32; 2],
    pub(crate) break_before: bool,
}

impl StrokeState {
    /// Retain one refused sample; adjacent continuations collapse into the newest.
    /// Returns `false` when the queue is full and the sample is dropped.
    pub(crate) fn retain_sample(&mut self, sample: RetainedSculptSample) -> bool {
        if let Some(previous) = self.retained_samples.back_mut() {
            let both_travel = !previous.step.hold && !sample.step.hold;
            let same_stationary_ray = previous.step.hold
                && sample.step.hold
                && crate::sculpt::worker::same_ray(&previous.step, &sample.step);
            if !previous.break_before
                && !sample.break_before
                && crate::sculpt::worker::same_brush_and_clip(
                    &previous.step,
                    &sample.step,
                )
                && (both_travel || same_stationary_ray)
            {
                let input_pointer = sample.pointer;
                *previous = sample;
                self.input_pointer = input_pointer;
                return true;
            }
        }
        if self.retained_samples.len() >= MAX_RETAINED_SCULPT_SAMPLES {
            return false;
        }
        self.input_pointer = sample.pointer;
        self.retained_samples.push_back(sample);
        true
    }
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod catalog_tests;

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;

#[cfg(test)]
mod tests;
