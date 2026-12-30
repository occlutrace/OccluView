//! Sculpt tool arming, queued presses, background session preparation and the stroke input buffer.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock, mpsc};
use std::thread;

use eframe::egui;
use glam::Affine3A;

use occluview_core::{Scene, SceneMesh, SceneMeshId};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::PreparedSceneTopology;

#[cfg(test)]
use crate::sculpt::kernel::BrushMode;
#[cfg(test)]
use crate::sculpt::kernel::test_support::{BrushStroke, DabDose};
use crate::sculpt::kernel::{BrushRayStep, BrushSession};
use crate::sculpt::worker::SculptWorker;

mod catalog;

mod scale;

mod session;
mod standby;

pub use catalog::{SculptTip, SculptToolKind};
pub use scale::{mean_uniform_scale, uniform_scale_factor};
pub use session::{DabFailure, DabOutcome, SculptSession};
pub use standby::StandbyVertices;

/// Interval between held sculpt dabs in seconds.
pub const HOLD_DAB_INTERVAL_SEC: f32 = 0.03;

const MAX_RETAINED_SCULPT_SAMPLES: usize = 64;

const MAX_PENDING_SCULPT_PRESSES: usize = 64;

/// Sculpt tool state: arming, stroke, pending presses, history and preparation.
#[derive(Default)]
pub struct SculptTool {
    /// Sculpt tool kind currently armed, if any.
    pub armed: Option<SculptToolKind>,
    /// Running worker for the prepared layer, if any.
    pub worker: Option<SculptWorker>,
    /// State of the stroke in progress, if any.
    pub stroke: Option<StrokeState>,
    /// Presses queued while the session was preparing.
    pub pending_presses: VecDeque<PendingSculptPress>,
    /// Whether a finish was requested and not yet queued.
    pub finish_requested: bool,
    /// Whether the finish must be retried after a blocked queue.
    pub finish_retry: bool,
    /// Pending undo or redo: `Some(true)` is redo; waits for sculpt to finish.
    pub pending_history: Option<bool>,
    /// Modifier keys seen on the previous frame, used to detect release between events.
    pub pointer_modifiers: egui::Modifiers,
    pending_preparation: Option<PendingSculptPreparation>,
    retired_preparations: Vec<thread::JoinHandle<()>>,
}

/// Pointer press awaiting a prepared sculpt session.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Movement, release and the two path breaks are independent facts of one press."
)]
pub struct PendingSculptPress {
    /// Target layer id.
    pub layer_id: SceneMeshId,
    /// Target layer topology id.
    pub topology_id: u64,
    /// Transform from world space to the layer's local space.
    pub world_to_local: Affine3A,
    /// Mesh-local millimeters per world millimeter.
    pub local_per_world: f32,
    /// Pointer position where the press started.
    pub press_pointer: [f32; 2],
    /// Most recent pointer position.
    pub latest_pointer: [f32; 2],
    /// Ray step captured at press time.
    pub start_step: BrushRayStep,
    /// Most recent ray step for the press.
    pub latest_step: BrushRayStep,
    /// Whether the pointer moved past the press threshold.
    pub moved: bool,
    /// Whether a path break precedes the latest step.
    pub break_before_latest: bool,
    /// Whether the pointer left the path after the latest step was recorded.
    pub break_after_latest: bool,
    /// Whether the pointer was released before the press was consumed.
    pub released: bool,
}

struct PendingSculptPreparation {
    layer_id: SceneMeshId,
    topology_id: u64,
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<Result<SculptSession, SculptPreparationError>>,
    thread: thread::JoinHandle<()>,
}

/// Why a background sculpt session could not be prepared.
#[derive(Debug)]
pub enum SculptPreparationError {
    /// Mesh preparation rejected the layer.
    Prepare(String),
    /// The preparation thread disconnected before sending a result.
    WorkerStopped,
}

/// Whether `entry` is a visible triangle mesh with at least one triangle.
pub fn is_sculptable(entry: &SceneMesh) -> bool {
    entry.is_visible_triangle_mesh()
}

impl SculptTool {
    /// Arm `kind`, or disarm it when already armed; clears the active stroke and queued
    /// presses.
    pub fn toggle(&mut self, kind: SculptToolKind) {
        self.stroke = None;
        self.pending_presses.clear();
        self.armed = if self.armed == Some(kind) {
            None
        } else {
            Some(kind)
        };
    }

    /// Disarm the tool and discard the prepared session.
    pub fn disarm(&mut self) {
        self.armed = None;
        self.invalidate_session();
    }

    /// Drop the session, stroke, queued presses, pending history and preparation.
    pub fn invalidate_session(&mut self) {
        self.stroke = None;
        self.pending_presses.clear();
        self.worker = None;
        self.finish_requested = false;
        self.finish_retry = false;
        self.pending_history = None;
        self.cancel_pending_preparation();
    }

    /// Whether the running worker serves `layer_id` with `topology_id`.
    pub fn session_matches(&self, layer_id: SceneMeshId, topology_id: u64) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| worker.layer_id == layer_id && worker.topology_id == topology_id)
    }

    /// Whether a preparation is in flight for `layer_id` with `topology_id`.
    pub fn pending_matches(&self, layer_id: SceneMeshId, topology_id: u64) -> bool {
        self.pending_preparation.as_ref().is_some_and(|pending| {
            pending.layer_id == layer_id && pending.topology_id == topology_id
        })
    }

    /// Whether the worker still has queued or uncollected work.
    pub fn worker_has_pending_work(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| !worker.is_quiescent())
    }

    /// Whether any stroke, press, preparation, worker work or history is pending.
    pub fn is_busy(&self) -> bool {
        self.stroke.is_some()
            || !self.pending_presses.is_empty()
            || self.pending_preparation.is_some()
            || self.worker_has_pending_work()
            || self.finish_requested
            || self.finish_retry
            || self.pending_history.is_some()
    }

    /// Whether a preparation is pending or its retired threads are still running.
    pub fn preparation_in_progress(&self) -> bool {
        self.pending_preparation.is_some()
            || self
                .retired_preparations
                .iter()
                .any(|worker| !worker.is_finished())
    }

    /// Append a press to the bounded queue; `false` when the queue is full.
    pub fn queue_pending_press(&mut self, press: PendingSculptPress) -> bool {
        if self.pending_presses.len() >= MAX_PENDING_SCULPT_PRESSES {
            return false;
        }
        self.pending_presses.push_back(press);
        true
    }

    /// Prepare a session for one layer; `true` only when a session for the same layer and
    /// topology is already ready.
    pub fn queue_preparation(&mut self, scene: Arc<Scene>, index: usize) -> bool {
        self.reap_finished_preparations();
        let Some(entry) = scene.meshes().get(index) else {
            return false;
        };
        if !is_sculptable(entry) {
            return false;
        }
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
                if !worker_cancel.load(Ordering::Relaxed) {
                    mesh.warm_bvh();
                }
                let scale = uniform_scale_factor(&transform).unwrap_or(1.0);
                let prepared = {
                    let buffers = mesh_edit_buffers_from_mesh(&mesh);
                    BrushSession::prepare(&buffers)
                        .map(|mut session| {
                            // A welded load sculpts like the soup file it came from.
                            if mesh.corners_are_samples() {
                                session.keep_edges();
                            }
                            session
                        })
                        .map_err(|error| SculptPreparationError::Prepare(error.to_string()))
                };
                let result = prepared.map(move |session| {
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
                        standby: StandbyVertices::default(),
                    }
                });
                if !worker_cancel.load(Ordering::Relaxed) {
                    // Receiver may be dropped when this preparation is retired.
                    drop(sender.send(result));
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

    /// Take a finished preparation result, or `None` while it is still running.
    pub fn poll_preparation(&mut self) -> Option<Result<SculptSession, SculptPreparationError>> {
        self.reap_finished_preparations();
        let pending = self.pending_preparation.take()?;
        match pending.receiver.try_recv() {
            Ok(result) => {
                // The preparation result arrives through the channel; join reaps the thread.
                drop(pending.thread.join());
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.pending_preparation = Some(pending);
                None
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                // The result channel closed; join reaps the failed preparation thread.
                drop(pending.thread.join());
                Some(Err(SculptPreparationError::WorkerStopped))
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
                // Retired preparation threads are reaped; their results are unused.
                drop(worker.join());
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
            // Retired preparation threads are reaped on tool drop.
            drop(worker.join());
        }
    }
}

/// Input state of one sculpt stroke.
pub struct StrokeState {
    /// Target layer id.
    pub layer_id: SceneMeshId,
    /// Last pointer position processed.
    pub last_pointer: [f32; 2],
    /// Latest pointer position from input.
    pub input_pointer: [f32; 2],
    /// Last ray step applied, if any.
    pub last_ray: Option<BrushRayStep>,
    /// Accumulated hold time at the last pointer position, in seconds.
    pub hold_seconds: f32,
    /// Whether a path break is queued for the next step.
    pub path_break_pending: bool,
    /// Whether a pointer release is pending.
    pub release_pending: bool,
    /// Retained ray samples waiting to be sent to the worker.
    pub retained_samples: VecDeque<RetainedSculptSample>,
}

/// A ray sample retained for resending to the worker.
#[derive(Clone, Debug, PartialEq)]
pub struct RetainedSculptSample {
    /// Ray sample.
    pub step: BrushRayStep,
    /// Pointer position for the sample.
    pub pointer: [f32; 2],
    /// Whether a path break precedes this sample.
    pub break_before: bool,
}

impl StrokeState {
    /// Retain a sample, coalescing it into the previous one when contiguous; `false` when
    /// the buffer is full.
    pub fn retain_sample(&mut self, sample: RetainedSculptSample) -> bool {
        if let Some(previous) = self.retained_samples.back_mut()
            && !previous.break_before
            && !sample.break_before
            && crate::sculpt::worker::ray_samples_coalesce(&previous.step, &sample.step)
        {
            let input_pointer = sample.pointer;
            *previous = sample;
            self.input_pointer = input_pointer;
            return true;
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
mod tests;
