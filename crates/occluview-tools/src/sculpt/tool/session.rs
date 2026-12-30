//! One prepared brush session over a scene layer: kernel mirror, display shadow,
//! publication and undo baseline.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use glam::Affine3A;

use occluview_core::{Mesh, SceneMeshId, Vertex};
use occluview_render::{PreparedSceneTopology, SculptTopologyDelta};

use crate::sculpt::kernel::{BrushRayStep, BrushSession, BrushStrokeOutcome};

/// One prepared sculpt session over a scene layer.
pub struct SculptSession {
    /// Id of the layer being sculpted.
    pub layer_id: SceneMeshId,
    /// Topology identity when prepared; a change forces re-preparation.
    pub topology_id: u64,
    /// Brush session over the layer's mesh buffers.
    pub session: BrushSession,
    /// Committed layer mesh that the shadow patches.
    pub base_mesh: Arc<Mesh>,
    /// Display vertices patched per dab; also the committed mesh source.
    pub shadow: Arc<RwLock<Vec<Vertex>>>,
    /// Prepared topology of the committed mesh.
    pub topology: PreparedSceneTopology,
    /// Transform from world space to the layer's local space.
    pub world_to_local: Affine3A,
    /// Mesh-local mm per world mm.
    pub local_per_world: f32,
    /// A dab in the open stroke changed geometry; consumed at Finish.
    pub dirty_stroke: bool,
    /// A dab in the open stroke changed topology; consumed at Finish.
    pub topology_dirty_stroke: bool,
    /// Pre-stroke mesh captured by the first dab; the undo baseline at Finish.
    pub stroke_start_mesh: Option<Arc<Mesh>>,
    /// Vertex buffer of the next commit, prepared ahead of it.
    pub standby: super::StandbyVertices,
}

/// Why a dab could not be applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DabFailure {
    /// The shadow lock is poisoned.
    ShadowPoisoned,
    /// Shadow and live vertex counts disagree.
    ShadowShapeMismatch {
        /// Number of vertices in the shadow.
        shadow_count: usize,
        /// Number of vertices in the live session.
        live_count: usize,
    },
    /// A moved vertex id addresses past the live vertices.
    InvalidVertexIndex {
        /// Moved vertex id that is out of range.
        vertex_id: usize,
        /// Number of live vertices.
        vertex_count: usize,
    },
}

/// One dab's result: published vertex and triangle changes, or a terminal failure.
#[derive(Default)]
pub struct DabOutcome {
    /// Vertex ids whose shadow positions or normals were written.
    pub touched: Vec<usize>,
    /// Triangle ids whose geometry changed.
    pub dirty_triangles: Vec<usize>,
    /// Topology change from remeshing, if any.
    pub topology_delta: Option<SculptTopologyDelta>,
    /// Terminal failure; on `Some`, no geometry was published.
    pub failure: Option<DabFailure>,
}

impl SculptSession {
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
    #[expect(
        clippy::result_large_err,
        reason = "the error is the terminal dab outcome returned directly to the caller"
    )]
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
        if let Err(failure) =
            self.patch_shadow(&outcome.touched_vertices, outcome.topology_delta.as_ref())
        {
            return DabOutcome {
                failure: Some(failure),
                ..DabOutcome::default()
            };
        }
        self.standby
            .note(outcome.touched_vertices.iter().copied().chain(
                outcome.topology_delta.iter().flat_map(|delta| {
                    delta
                        .updated_vertices
                        .iter()
                        .map(|update| update.vertex as usize)
                }),
            ));
        self.dirty_stroke = true;
        self.topology_dirty_stroke |= topology_changed;
        DabOutcome {
            touched: outcome.touched_vertices,
            dirty_triangles,
            topology_delta: outcome.topology_delta,
            failure: None,
        }
    }

    /// The undo baseline. Between strokes the shadow holds exactly the committed layer mesh,
    /// so that mesh is the baseline and the first dab copies nothing.
    fn snapshot_mesh(&self) -> Result<Arc<Mesh>, DabFailure> {
        let shadow = self.shadow.read().map_err(|_| DabFailure::ShadowPoisoned)?;
        let shadow_count = shadow.len();
        let live_count = self.session.vertices().len();
        if shadow_count != live_count || self.base_mesh.vertices().len() != shadow_count {
            return Err(DabFailure::ShadowShapeMismatch {
                shadow_count,
                live_count,
            });
        }
        debug_assert!(
            shadow.as_slice() == self.base_mesh.vertices(),
            "the shadow moved outside a stroke"
        );
        Ok(Arc::clone(&self.base_mesh))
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

#[cfg(any(test, feature = "test-support"))]
mod test_support;
