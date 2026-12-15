//! One prepared brush session over a scene layer: kernel mirror, display shadow,
//! per-dab publication and the undo baseline.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use glam::Affine3A;

use occluview_core::{Mesh, SceneMeshId, Vertex};
use occluview_render::{PreparedSceneTopology, SculptTopologyDelta};

use crate::sculpt::kernel::{BrushRayStep, BrushSession, BrushStrokeOutcome};
#[cfg(test)]
use crate::sculpt::kernel::{BrushMode, BrushStroke, DabDose};
#[cfg(test)]
use super::SculptTip;

/// One prepared brush session over a layer: kernel state, display shadow and transform.
pub(crate) struct SculptSession {
    pub(crate) layer_id: SceneMeshId,
    /// Topology identity when prepared; a change forces re-preparation.
    pub(crate) topology_id: u64,
    pub(crate) session: BrushSession,
    pub(crate) base_mesh: Arc<Mesh>,
    /// Display vertices patched per dab; also the committed mesh source.
    pub(crate) shadow: Arc<RwLock<Vec<Vertex>>>,
    pub(crate) topology: PreparedSceneTopology,
    pub(crate) world_to_local: Affine3A,
    /// Mesh-local mm per world mm.
    pub(crate) local_per_world: f32,
    /// A dab in the open stroke changed geometry; consumed at Finish.
    pub(crate) dirty_stroke: bool,
    pub(crate) topology_dirty_stroke: bool,
    /// Pre-stroke mesh captured by the first dab; the undo baseline at Finish.
    pub(crate) stroke_start_mesh: Option<Arc<Mesh>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DabFailure {
    /// The shadow lock was poisoned; the live geometry is unreadable.
    ShadowPoisoned,
    /// The shadow and kernel shapes differ, or the topology delta does not match the shadow.
    ShadowShapeMismatch {
        shadow_count: usize,
        live_count: usize,
    },
    /// A moved vertex id is at or past the kernel vertex count.
    InvalidVertexIndex {
        vertex_id: usize,
        vertex_count: usize,
    },
}

/// One dab's result: published vertex and triangle changes, or a terminal failure.
#[derive(Default)]
pub(crate) struct DabOutcome {
    /// Vertex ids whose shadow positions or normals were written.
    pub(crate) touched: Vec<usize>,
    /// Triangle ids the kernel marked dirty.
    pub(crate) dirty_triangles: Vec<usize>,
    /// Appended vertices and changed faces when the dab changed topology.
    pub(crate) topology_delta: Option<SculptTopologyDelta>,
    /// Terminal failure; on `Some`, no geometry was published.
    pub(crate) failure: Option<DabFailure>,
}

impl SculptSession {
    #[cfg(test)]
    pub(crate) fn apply_dab(&mut self, stroke: BrushStroke, mode: BrushMode) -> DabOutcome {
        self.apply_dab_tipped(stroke, mode, SculptTip::Ball, None)
    }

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

    /// Cancellable variant; `None` means the dab was cancelled.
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
        if let Err(outcome) = self.ensure_stroke_baseline() {
            return Some(outcome);
        }
        let outcome = match cancel {
            Some(cancel) => self
                .session
                .apply_dab_cancellable(stroke, mode, tip, axis, dose, cancel)?,
            None => self
                .session
                .apply_dab(stroke, mode, tip, axis, dose),
        };
        Some(self.publish_outcome(outcome))
    }

    /// Apply one ray step; `None` means the stop flag fired and the session must be discarded.
    pub(in crate::sculpt) fn apply_ray_step_cancellable(
        &mut self,
        step: &BrushRayStep,
        elapsed_ms: f64,
        cancel: &AtomicBool,
    ) -> Option<DabOutcome> {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Err(outcome) = self.ensure_stroke_baseline() {
            return Some(outcome);
        }
        let outcome = self
            .session
            .apply_ray_step_cancellable(step, elapsed_ms, cancel)?;
        Some(self.publish_outcome(outcome))
    }

    /// Snapshot the pre-stroke mesh once; `Err` is the terminal dab outcome.
    fn ensure_stroke_baseline(&mut self) -> Result<(), DabOutcome> {
        if self.stroke_start_mesh.is_some() {
            return Ok(());
        }
        match self.snapshot_mesh() {
            Ok(snapshot) => {
                self.stroke_start_mesh = Some(snapshot);
                Ok(())
            }
            Err(failure) => Err(DabOutcome {
                failure: Some(failure),
                ..DabOutcome::default()
            }),
        }
    }

    fn publish_outcome(&mut self, outcome: BrushStrokeOutcome) -> DabOutcome {
        let topology_changed = outcome.topology_changed();
        if outcome.touched_vertices.is_empty() && !topology_changed {
            return DabOutcome::default();
        }
        let dirty_triangles = outcome.dirty_triangles;
        if let Err(failure) = self.patch_shadow(
            &outcome.touched_vertices,
            outcome.topology_delta.as_ref(),
        ) {
            return DabOutcome {
                failure: Some(failure),
                ..DabOutcome::default()
            };
        }
        self.dirty_stroke = true;
        self.topology_dirty_stroke |= topology_changed;
        DabOutcome {
            touched: outcome.touched_vertices,
            dirty_triangles,
            topology_delta: outcome.topology_delta,
            failure: None,
        }
    }

    /// The layer mesh as a cold undo baseline; caches rebuild on restore.
    fn snapshot_mesh(&self) -> Result<Arc<Mesh>, DabFailure> {
        let shadow = self.shadow.read().map_err(|_| DabFailure::ShadowPoisoned)?;
        let shadow_count = shadow.len();
        let live_count = self.session.vertices().len();
        if shadow_count != live_count {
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
                live_count,
            })
    }

    /// Copy moved positions and normals into the shadow, appending remeshed rows from the mirror.
    pub(super) fn patch_shadow(
        &mut self,
        moved: &[usize],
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
                    .map(crate::sculpt::kernel::vertex_from_edit_vertex),
            );
        }
        for &vertex_id in moved {
            let source = live[vertex_id];
            let target = &mut shadow[vertex_id];
            target.position = source.position;
            target.normal = source.normal;
        }
        Ok(())
    }
}
