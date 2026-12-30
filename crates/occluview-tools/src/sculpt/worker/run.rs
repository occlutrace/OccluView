//! Sculpt worker loop that drains queued commands and publishes updates.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use occluview_core::{Mesh, MeshDelta};
use rayon::prelude::*;

use crate::sculpt::kernel::vertex_from_edit_vertex;
use crate::sculpt::tool::{DabFailure, DabOutcome, SculptSession};

use super::queue::SculptCommandQueue;
use super::resample::{Dab, StrokeResampler};
use super::state::WorkerState;
use super::{SculptCommand, SculptCompletion, SculptFailure};

/// Run queued commands until the queue closes, the worker stops or a command latches a failure.
pub(super) fn run_worker(
    session: SculptSession,
    queue: Arc<SculptCommandQueue>,
    state: Arc<WorkerState>,
    pool: rayon::ThreadPool,
) {
    run_worker_with(
        session,
        queue,
        state,
        pool,
        SculptCommandQueue::next_command,
        || {},
    );
}

/// Run queued commands with `next_command` supplying each command; `None` stops the loop.
#[expect(
    clippy::too_many_arguments,
    reason = "the worker loop shares its command and geometry callbacks with test workers"
)]
pub(super) fn run_worker_with(
    mut session: SculptSession,
    queue: Arc<SculptCommandQueue>,
    state: Arc<WorkerState>,
    pool: rayon::ThreadPool,
    mut next_command: impl FnMut(&SculptCommandQueue) -> Option<SculptCommand>,
    mut on_geometry_update: impl FnMut(),
) {
    let mut path = StrokeResampler::default();
    let mut dabs: Vec<Dab> = Vec::new();
    session.standby.arm(&session.base_mesh);
    'commands: while let Some(command) = next_command(&queue) {
        if state.stopping.load(Ordering::Acquire) {
            queue.mark_idle();
            break;
        }
        // The dabs a command completes come before what the command itself does.
        match &command {
            SculptCommand::RayStep { step, first, .. } => {
                if *first {
                    path.begin();
                }
                path.push(step, &mut dabs);
            }
            SculptCommand::BreakPath { .. } | SculptCommand::Finish => path.flush(&mut dabs),
            SculptCommand::PrimeWallRegion { .. } => {}
        }
        for dab in dabs.drain(..) {
            state.begin_geometry_update();
            on_geometry_update();
            let outcome = pool.install(|| {
                session.apply_ray_step_cancellable(&dab.step, dab.elapsed_ms, &state.stopping)
            });
            if !publish_outcome(outcome, &state, &queue) {
                break 'commands;
            }
        }
        match command {
            SculptCommand::RayStep { .. } => {}
            SculptCommand::BreakPath { .. } => {
                session.session.break_ray_path();
            }
            SculptCommand::PrimeWallRegion {
                center,
                radius_mm,
                budget,
            } => {
                session.session.prime_wall_region(center, radius_mm, budget);
            }
            SculptCommand::Finish => {
                if !finish_stroke(&mut session, &state, &queue) {
                    break;
                }
            }
        }
        queue.mark_idle();
    }
}

/// The layer's mesh with the stroke in it, sharing what the stroke left unchanged.
fn committed_mesh(
    session: &mut SculptSession,
    topology_dirty: bool,
) -> Result<Arc<Mesh>, SculptFailure> {
    let Ok(shadow) = session.shadow.read() else {
        return Err(SculptFailure::ShadowPoisoned);
    };
    if topology_dirty {
        let live = session.session.vertices();
        let row = |id: usize| vertex_from_edit_vertex(live[id]);
        let vertices = session.standby.take(&session.base_mesh, live.len(), row);
        debug_assert!(
            vertices
                .iter()
                .enumerate()
                .all(|(id, &vertex)| vertex == row(id)),
            "a remeshing stroke changed a vertex it did not report"
        );
        occluview_mesh_edit::mesh_from_sculpt_rows_like(
            &session.base_mesh,
            vertices,
            session.session.indices().par_iter().copied().collect(),
        )
        .map(Arc::new)
        .map_err(|error| SculptFailure::TopologyRebuild {
            detail: error.to_string(),
        })
    } else {
        let vertices = session
            .standby
            .take(&session.base_mesh, shadow.len(), |id| shadow[id]);
        debug_assert!(
            vertices == *shadow,
            "a stroke changed a vertex it did not report"
        );
        session
            .base_mesh
            // The live picking tree becomes this mesh's tree below, so none is refit here.
            .with_sculpted_vertices_uncached(vertices)
            .map(Arc::new)
            .ok_or(SculptFailure::VertexCountChanged)
    }
}

/// Commit the finished stroke as one undoable mesh; `false` means stop.
fn finish_stroke(
    session: &mut SculptSession,
    state: &WorkerState,
    queue: &SculptCommandQueue,
) -> bool {
    state.begin_geometry_update();
    session.session.finish_stroke();
    let dirty = session.dirty_stroke;
    session.dirty_stroke = false;
    let topology_dirty = session.topology_dirty_stroke;
    session.topology_dirty_stroke = false;
    let start_mesh = session.stroke_start_mesh.take();
    if !dirty {
        state.finish_geometry_update();
        return true;
    }
    let Some(before) = start_mesh else {
        state.set_error(SculptFailure::MissingUndoBaseline);
        // A missing undo baseline is terminal: stop rather than publish past a lost boundary.
        return finish_geometry_and_stop(state, queue);
    };
    let mesh = match committed_mesh(session, topology_dirty) {
        Ok(mesh) => mesh,
        Err(failure) => {
            state.set_error(failure);
            return finish_geometry_and_stop(state, queue);
        }
    };
    session.base_mesh = Arc::clone(&mesh);
    session.topology = occluview_render::PreparedSceneTopology::from_mesh(&mesh);
    session.topology_id = mesh.topology_id();
    // The live tree becomes the mesh's own, so nothing is built from scratch here.
    state.reset_pick_geometry(
        Arc::clone(&mesh),
        session.session.indices().par_iter().copied().collect(),
    );
    mesh.warm_bvh();
    // Read here so that the frame thread does not.
    let _bbox = mesh.bbox();
    let undo = MeshDelta::between(&mesh, &before);
    if state.has_error() {
        return finish_geometry_and_stop(state, queue);
    }
    state.finish_geometry_update();
    let geometry_revision = state.content_revision.load(Ordering::Acquire);
    if !state.push_completion(SculptCompletion {
        before,
        mesh,
        undo,
        geometry_revision,
    }) {
        queue.mark_idle();
        return false;
    }
    session.standby.arm(&session.base_mesh);
    // The cut disc asks for the frame on the frame thread; have it ready.
    let committed = Arc::clone(&session.base_mesh);
    rayon::spawn(move || {
        let _frame = committed.principal_frame_cached();
    });
    true
}

fn finish_geometry_and_stop(state: &WorkerState, queue: &SculptCommandQueue) -> bool {
    state.finish_geometry_update();
    queue.mark_idle();
    false
}

fn sculpt_failure_from_dab(failure: DabFailure) -> SculptFailure {
    match failure {
        DabFailure::ShadowPoisoned => SculptFailure::ShadowPoisoned,
        DabFailure::ShadowShapeMismatch {
            shadow_count,
            live_count,
        } => {
            tracing::error!(
                shadow_count,
                live_count,
                "sculpt display shadow shape differs from kernel mesh"
            );
            SculptFailure::ShadowShapeMismatch
        }
        DabFailure::InvalidVertexIndex {
            vertex_id,
            vertex_count,
        } => {
            tracing::error!(
                vertex_id,
                vertex_count,
                "sculpt kernel returned an invalid vertex id"
            );
            SculptFailure::InvalidVertexIndex
        }
    }
}

/// Publish one dab outcome. `false` means the worker must stop.
fn publish_outcome(
    outcome: Option<DabOutcome>,
    state: &WorkerState,
    queue: &SculptCommandQueue,
) -> bool {
    let Some(outcome) = outcome else {
        return finish_geometry_and_stop(state, queue);
    };
    if let Some(failure) = outcome.failure {
        state.set_error(sculpt_failure_from_dab(failure));
        return finish_geometry_and_stop(state, queue);
    }
    if let Some(delta) = outcome.topology_delta {
        state.record_topology(delta);
    } else {
        state.record_touched(outcome.touched, outcome.dirty_triangles);
    }
    state.finish_geometry_update();
    if state.has_error() {
        queue.mark_idle();
        return false;
    }
    true
}

/// Extract the text from a panic payload; non-string payloads yield a placeholder.
pub(super) fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_string();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    "non-string panic payload".to_string()
}
