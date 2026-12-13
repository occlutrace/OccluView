//! State for interactive sculpt brushes.

use crate::sculpt::sculpt_kernel::BrushSession;
use crate::sculpt::sculpt_kernel::{BrushMode, BrushRayStep};
#[cfg(test)]
use crate::sculpt::sculpt_kernel::{BrushStroke, DabDose};
use crate::sculpt::sculpt_worker::SculptWorker;
use eframe::egui;
use glam::Affine3A;
use occluview_core::{Mesh, Scene, SceneMeshId, Vertex};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::{PreparedSceneTopology, SculptTopologyDelta};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, RwLock};
use std::thread;

mod catalog;
mod scale;
pub(crate) use catalog::{SculptTip, SculptToolKind};
pub(crate) use scale::{mean_uniform_scale, uniform_scale_factor};

/// Minimum dwell, in seconds, before a stationary dab is submitted.
pub(crate) const HOLD_DAB_INTERVAL_SEC: f32 = 0.03;
/// Bound caller-side retries while the worker's smaller queue is saturated.
pub(crate) const MAX_RETAINED_SCULPT_SAMPLES: usize = 64;
/// The armed tool plus the persistent kernel session and the live drag.
#[derive(Default)]
pub(crate) struct SculptTool {
    /// The armed tool; `None` = sculpting off, selection gestures own the
    /// primary button again.
    pub(crate) armed: Option<SculptToolKind>,
    /// Persistent background kernel, kept alive across strokes on the same
    /// layer. The UI never runs a dab synchronously.
    pub(crate) worker: Option<SculptWorker>,
    /// Bookkeeping for the drag currently in flight (button held).
    pub(crate) stroke: Option<StrokeState>,
    /// Presses captured while a preparation or an earlier stroke is still
    /// finishing; their rays and brush settings are captured on the input edge and
    /// completed gestures stay FIFO until the worker can accept them.
    pub(crate) pending_presses: VecDeque<PendingSculptPress>,
    /// A mesh-edit Done action waits for the background commit before closing
    /// the edit session, so a fast click cannot discard a valid stroke.
    pub(crate) finish_requested: bool,
    /// A rejected or unfinished stroke boundary; retried from the worker poll
    /// once the worker's Apply queue and retained samples have drained.
    pub(crate) finish_retry: bool,
    /// Pending navigation: `Some(true)` = redo, `Some(false)` = undo; waits for
    /// the asynchronous sculpt completion before swapping scenes.
    pub(crate) pending_history: Option<bool>,
    /// Last completed raw modifier state, for replaying same-frame pointer
    /// movements around a `ModifiersChanged` event in the correct order.
    pub(crate) pointer_modifiers: egui::Modifiers,
    pending_preparation: Option<PendingSculptPreparation>,
    /// Cancelled preparation threads still inside a non-cancellable kernel
    /// phase; joined here so no worker leaks.
    retired_preparations: Vec<thread::JoinHandle<()>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PendingSculptPress {
    pub(crate) layer_id: SceneMeshId,
    pub(crate) topology_id: u64,
    pub(crate) world_to_local: Affine3A,
    pub(crate) local_per_world: f32,
    pub(crate) press_pointer: [f32; 2],
    pub(crate) latest_pointer: [f32; 2],
    pub(crate) start_step: BrushRayStep,
    pub(crate) latest_step: BrushRayStep,
    pub(crate) moved: bool,
    /// An overlay or an offscreen interval was crossed after this press.
    /// The endpoint must start a fresh kernel path, without closing history.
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

impl SculptTool {
    /// Toggle a tool. A switch ends the drag and clears queued presses but
    /// keeps the prepared session.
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
        self.stroke = None;
        self.pending_presses.clear();
        self.finish_requested = false;
        self.finish_retry = false;
        self.pending_history = None;
        self.worker = None;
        self.cancel_pending_preparation();
    }

    /// Drop the prepared session and live stroke while keeping the tool armed.
    /// Re-prepare after a scene change even when the topology id is unchanged.
    pub(crate) fn invalidate_session(&mut self) {
        self.stroke = None;
        self.pending_presses.clear();
        self.worker = None;
        self.finish_requested = false;
        self.finish_retry = false;
        self.pending_history = None;
        self.cancel_pending_preparation();
    }

    /// Whether a valid worker already covers `layer_id` at
    /// `topology_id` (so no re-prepare is needed for the next stroke).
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

    /// Whether a mesh edit must wait for Sculpt to settle. `worker` can exist
    /// idle for instant next-stroke reuse, so its presence alone is not busy.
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

    /// Keep the UI-side backlog in order. A later click never replaces an
    /// accepted press while a scan-sized session is still preparing.
    pub(crate) fn queue_pending_press(&mut self, press: PendingSculptPress) -> bool {
        const MAX_PENDING_SCULPT_PRESSES: usize = 64;
        if self.pending_presses.len() >= MAX_PENDING_SCULPT_PRESSES {
            return false;
        }
        self.pending_presses.push_back(press);
        true
    }

    /// Queue background preparation for one layer. Returns true only when a
    /// matching session is already ready.
    pub(crate) fn queue_preparation(&mut self, scene: Arc<Scene>, index: usize) -> bool {
        self.reap_finished_preparations();
        let Some(entry) = scene.meshes().get(index) else {
            return false;
        };
        if !entry.visible || entry.mesh.is_point_cloud() || entry.mesh.triangle_count() == 0 {
            return false;
        }
        // A scalar brush radius is valid only for a rigid or uniform-scale
        // transform.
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
        // Do not overlap scan-sized preparations while a cancelled worker is
        // still finishing its non-cancellable phase.
        if !self.retired_preparations.is_empty() {
            return false;
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);

        // Pass only the target mesh to the preparation worker. Keeping an
        // `Arc<Scene>` there would conflict with in-place scene edits.
        let mesh = entry.mesh.clone();
        let transform = entry.transform;
        drop(scene);

        let spawned = thread::Builder::new()
            .name("occluview-sculpt-prepare".to_string())
            .spawn(move || {
                if worker_cancel.load(Ordering::Relaxed) {
                    return;
                }
                // The BVH build cannot be interrupted; check cancellation
                // before it and let picking build it on demand otherwise.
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

/// A prepared kernel session over one layer, transferred into the worker.
pub(crate) struct SculptSession {
    /// The sculpted layer's stable identity.
    pub(crate) layer_id: SceneMeshId,
    /// The layer mesh's topology identity when prepared; the session is re-prepared
    /// after a scene reinstall or when a non-sculpt edit or undo changes this value.
    pub(crate) topology_id: u64,
    /// The geometry kernel.
    pub(crate) session: BrushSession,
    /// Immutable mesh template for building committed meshes. Cloned once when
    /// preparation is queued; the commit path shares it by `Arc`.
    pub(crate) base_mesh: Arc<Mesh>,
    /// Display vertex array patched per dab and streamed to the GPU; also the
    /// source of the committed mesh.
    pub(crate) shadow: Arc<RwLock<Vec<Vertex>>>,
    /// GPU topology identity of the mesh being sculpted: routes the live
    /// sparse vertex write to the right prepared-scene entry.
    pub(crate) topology: PreparedSceneTopology,
    /// World → mesh-local transform for dab centers and the view direction.
    pub(crate) world_to_local: Affine3A,
    /// Mesh-local mm per world mm (1 / uniform scale), to convert the world
    /// brush radius into the kernel's local units.
    pub(crate) local_per_world: f32,
    /// Whether the current stroke changed geometry.
    pub(crate) dirty_stroke: bool,
    /// Whether the current stroke changed connectivity.
    pub(crate) topology_dirty_stroke: bool,
    /// The complete pre-stroke mesh used by Undo, including topology.
    pub(crate) stroke_start_mesh: Option<Arc<Mesh>>,
}

/// Read-mostly pick state: the original mesh's BVH plus live shadow vertices;
/// triangles dirtied since the last refit are checked outside that tree.
pub(crate) struct SculptPickState {
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) shadow: Arc<RwLock<Vec<Vertex>>>,
    pub(crate) dirty_triangles: Vec<usize>,
    /// Current live triangle rows, including appended and rewired faces.
    pub(crate) indices: Vec<u32>,
}

/// What one dab produced for the prepared GPU entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DabFailure {
    /// The shadow lock was poisoned; the worker must abort because no
    /// consistent undo baseline can be published.
    ShadowPoisoned,
    /// The display shadow's vertex count differs from the kernel mesh.
    /// Publishing any subset would make the GPU and the undo baseline disagree.
    ShadowShapeMismatch {
        shadow_count: usize,
        live_count: usize,
    },
    /// The kernel returned an id outside its prepared vertex array.
    InvalidVertexIndex {
        vertex_id: usize,
        vertex_count: usize,
    },
}

#[derive(Default)]
pub(crate) struct DabOutcome {
    /// Vertex ids whose position or normal changed, for a sparse GPU write.
    /// Empty when the dab made no displayable change.
    pub(crate) touched: Vec<usize>,
    /// Triangles that must be considered against the live shadow by the
    /// interactive raycast.
    pub(crate) dirty_triangles: Vec<usize>,
    /// Vertex and face rows changed by this dab's remesh.
    pub(crate) topology_delta: Option<SculptTopologyDelta>,
    /// The dab result cannot be published; the worker must abort rather than
    /// leave the GPU or undo history stale.
    pub(crate) failure: Option<DabFailure>,
}

impl SculptSession {
    /// Apply one dab in mesh-local space, mark the stroke dirty when geometry
    /// changed, and return touched ids plus the topology delta. A changed stroke
    /// gets an undo entry; an empty dab does not.
    #[cfg(test)]
    pub(crate) fn apply_dab(&mut self, stroke: BrushStroke, mode: BrushMode) -> DabOutcome {
        self.apply_dab_inner(stroke, mode, None, SculptTip::Ball, None, DabDose::FULL_DOSE)
            .unwrap_or_default()
    }

    /// Test-only: one dab with an explicit tip and stroke bearing.
    #[cfg(test)]
    pub(crate) fn apply_dab_tipped(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
    ) -> DabOutcome {
        self.apply_dab_inner(stroke, mode, None, tip, axis, DabDose::FULL_DOSE)
            .unwrap_or_default()
    }

    /// Cancellable worker variant. A cancel returns `None`: the worker owns the
    /// partial session and shadow, and discards both.
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    pub(crate) fn apply_dab_cancellable(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        cancel: &AtomicBool,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
    ) -> Option<DabOutcome> {
        self.apply_dab_inner(stroke, mode, Some(cancel), tip, axis, dose)
    }

    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    fn apply_dab_inner(
        &mut self,
        stroke: BrushStroke,
        mode: BrushMode,
        cancel: Option<&AtomicBool>,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
    ) -> Option<DabOutcome> {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return None;
        }
        if self.stroke_start_mesh.is_none() {
            match self.snapshot_mesh() {
                Ok(snapshot) => self.stroke_start_mesh = Some(snapshot),
                Err(failure) => {
                    return Some(DabOutcome {
                        failure: Some(failure),
                        ..DabOutcome::default()
                    });
                }
            }
        }
        let outcome = match cancel {
            Some(cancel) => self
                .session
                .apply_dab_cancellable(stroke, mode, tip, axis, dose, cancel)?,
            None => self
                .session
                .apply_dab(stroke, mode, tip, axis, dose),
        };
        let topology_changed = outcome.topology_changed();
        if outcome.touched_vertices.is_empty() && !topology_changed {
            return Some(DabOutcome::default());
        }
        let dirty_triangles = outcome.dirty_triangles;
        // The kernel reports every vertex whose position or normal changed in
        // one list, so there is no separate normal-only scope to patch.
        if let Err(failure) = self.patch_shadow(
            &outcome.touched_vertices,
            &[],
            outcome.topology_delta.as_ref(),
        ) {
            return Some(DabOutcome {
                touched: Vec::new(),
                dirty_triangles: Vec::new(),
                topology_delta: None,
                failure: Some(failure),
            });
        }
        self.dirty_stroke = true;
        self.topology_dirty_stroke |= topology_changed;
        let touched = outcome.touched_vertices;
        Some(DabOutcome {
            touched,
            dirty_triangles,
            topology_delta: outcome.topology_delta,
            failure: None,
        })
    }

    /// Apply one viewport ray sample; the kernel traces from its previous
    /// sample and returns the moved vertices and topology for this step.
    pub(crate) fn apply_ray_step_cancellable(
        &mut self,
        step: &BrushRayStep,
        elapsed_ms: f64,
        cancel: &AtomicBool,
    ) -> Option<DabOutcome> {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if self.stroke_start_mesh.is_none() {
            match self.snapshot_mesh() {
                Ok(snapshot) => self.stroke_start_mesh = Some(snapshot),
                Err(failure) => {
                    return Some(DabOutcome {
                        failure: Some(failure),
                        ..DabOutcome::default()
                    });
                }
            }
        }
        let outcome = self
            .session
            .apply_ray_step_cancellable(step, elapsed_ms, cancel)?;
        let topology_changed = outcome.topology_changed();
        if outcome.touched_vertices.is_empty() && !topology_changed {
            return Some(DabOutcome::default());
        }
        let dirty_triangles = outcome.dirty_triangles;
        if let Err(failure) = self.patch_shadow(
            &outcome.touched_vertices,
            &[],
            outcome.topology_delta.as_ref(),
        ) {
            return Some(DabOutcome {
                touched: Vec::new(),
                dirty_triangles: Vec::new(),
                topology_delta: None,
                failure: Some(failure),
            });
        }
        self.dirty_stroke = true;
        self.topology_dirty_stroke |= topology_changed;
        Some(DabOutcome {
            touched: outcome.touched_vertices,
            dirty_triangles,
            topology_delta: outcome.topology_delta,
            failure: None,
        })
    }

    /// Current layer mesh (template plus shadow) as a cold undo baseline;
    /// derived caches are rebuilt on restoration.
    fn snapshot_mesh(&self) -> Result<Arc<Mesh>, DabFailure> {
        let shadow = self.shadow.read().map_err(|_| DabFailure::ShadowPoisoned)?;
        let shadow_count = shadow.len();
        let live_count = self.session.vertices().len();
        if shadow_count != live_count || self.base_mesh.vertices().len() != live_count {
            return Err(DabFailure::ShadowShapeMismatch {
                shadow_count,
                live_count,
            });
        }
        self.base_mesh
            .with_sculpted_vertices_uncached(shadow.clone())
            .map(Arc::new)
            .ok_or(DabFailure::ShadowShapeMismatch {
                shadow_count,
                live_count: self.base_mesh.vertices().len(),
            })
    }

    /// Copy live positions and normals of touched vertices into the shadow;
    /// colour and UV stay untouched.
    pub(crate) fn patch_shadow(
        &mut self,
        moved: &[usize],
        normal_vertices: &[usize],
        topology_delta: Option<&SculptTopologyDelta>,
    ) -> Result<(), DabFailure> {
        let mut shadow = self
            .shadow
            .write()
            .map_err(|_| DabFailure::ShadowPoisoned)?;
        let live = self.session.vertices();
        let shadow_count = shadow.len();
        let live_count = live.len();
        let append_count_matches = topology_delta.is_some_and(|delta| {
            delta.base_vertex_count == shadow_count
                && delta
                    .base_vertex_count
                    .checked_add(delta.appended_vertices.len())
                    == Some(live_count)
        });
        if (topology_delta.is_some() && !append_count_matches)
            || (topology_delta.is_none() && shadow_count != live_count)
        {
            return Err(DabFailure::ShadowShapeMismatch {
                shadow_count,
                live_count,
            });
        }
        if let Some(vertex_id) = moved
            .iter()
            .chain(normal_vertices.iter())
            .copied()
            .find(|&vertex_id| vertex_id >= live_count)
        {
            return Err(DabFailure::InvalidVertexIndex {
                vertex_id,
                vertex_count: live_count,
            });
        }
        if topology_delta.is_some() {
            shadow.extend(
                live[shadow_count..]
                    .iter()
                    .copied()
                    .map(crate::sculpt::sculpt_kernel::vertex_from_edit_vertex),
            );
        }
        for &vertex_id in moved {
            let source = live[vertex_id];
            let target = &mut shadow[vertex_id];
            target.position = source.position;
            // Moved ids normally also carry normals; copying both keeps the
            // position update self-contained.
            target.normal = source.normal;
        }
        for &vertex_id in normal_vertices {
            shadow[vertex_id].normal = live[vertex_id].normal;
        }
        Ok(())
    }
}

/// Bookkeeping for one live drag (button held): the last submitted viewport
/// ray and the stationary-hold timer that reports dwell to the kernel.
pub(crate) struct StrokeState {
    /// The layer this drag started on; dabs that land on another layer are
    /// ignored so a drag never bleeds across arches.
    pub(crate) layer_id: SceneMeshId,
    /// Latest screen coordinate whose ray the worker accepted.
    pub(crate) last_pointer: [f32; 2],
    /// Latest pointer captured into the worker queue or bounded retry FIFO.
    pub(crate) input_pointer: [f32; 2],
    /// Last ray captured by the input layer. The worker owns authoritative
    /// path continuity; this also drives the cursor while samples are queued.
    pub(crate) last_ray: Option<BrushRayStep>,
    /// Seconds accumulated since the last dab while (near) stationary.
    pub(crate) hold_seconds: f32,
    /// The pointer crossed a region whose samples are not owned by Sculpt.
    /// Queue an ordered kernel path break before the next accepted ray.
    pub(crate) path_break_pending: bool,
    /// The physical release arrived; retained rays must drain before Finish.
    pub(crate) release_pending: bool,
    /// Ordered samples refused by the worker queue. A path break belongs to
    /// the sample after the gap, so it stays attached to that sample.
    pub(crate) retained_samples: VecDeque<RetainedSculptSample>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RetainedSculptSample {
    pub(crate) step: BrushRayStep,
    pub(crate) pointer: [f32; 2],
    pub(crate) break_before: bool,
}

impl StrokeState {
    /// Retain one refused sample without advancing the worker-accepted pointer.
    /// Unbroken adjacent travel or same-ray holds with the same brush and
    /// visibility collapse into the newest sample; dispatch timing sets the dose.
    pub(crate) fn retain_sample(&mut self, sample: RetainedSculptSample) -> bool {
        if let Some(previous) = self.retained_samples.back_mut() {
            let both_travel = !previous.step.hold && !sample.step.hold;
            let same_stationary_ray = previous.step.hold
                && sample.step.hold
                && crate::sculpt::sculpt_worker::same_ray(&previous.step, &sample.step);
            if !previous.break_before
                && !sample.break_before
                && crate::sculpt::sculpt_worker::same_brush_and_clip(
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
#[path = "tool_tests.rs"]
mod tests;
