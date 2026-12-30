//! White-box tests for `SculptTool` and the retained pointer-sample buffer.

use std::collections::VecDeque;
use std::sync::Arc;

use occluview_core::test_support::quad_mesh;
use occluview_core::{Scene, SceneMesh};

use super::*;

mod catalog;
mod session;
mod units;

/// Preparation reads as busy so a Done or undo edit cannot invalidate the session being built.
#[test]
fn sculpt_preparation_counts_as_busy_before_the_worker_exists() {
    let mut tool = SculptTool::default();
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(
        quad_mesh(Some("prepare-busy")).expect("test mesh"),
    ));
    let scene = Arc::new(scene);
    let layer_id = scene.meshes()[index].id();
    let topology_id = scene.meshes()[index].mesh.topology_id();

    tool.queue_preparation(Arc::clone(&scene), index);

    assert!(
        tool.worker.is_none(),
        "the worker lands only after preparation"
    );
    assert!(
        tool.pending_matches(layer_id, topology_id),
        "the preparation must be in flight"
    );
    assert!(
        tool.is_busy(),
        "a mesh edit must wait for the session that is still being prepared"
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let result = tool
        .pending_preparation
        .as_ref()
        .expect("preparation worker")
        .receiver
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .expect("preparation never landed");
    let pending = tool.pending_preparation.take().expect("preparation worker");
    drop(pending.thread.join());
    let session = result.expect("the preparation worker succeeds");
    assert_eq!(session.layer_id, layer_id);
    assert!(
        !tool.is_busy(),
        "a landed, idle session is not work the guards have to wait for"
    );
}

#[test]
fn an_abandoned_preparation_never_installs_its_session() {
    let mut tool = SculptTool::default();
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(
        quad_mesh(Some("abandoned-preparation")).expect("test mesh"),
    ));
    let scene = Arc::new(scene);
    let layer_id = scene.meshes()[index].id();
    let topology_id = scene.meshes()[index].mesh.topology_id();

    assert!(
        !tool.queue_preparation(Arc::clone(&scene), index),
        "a fresh preparation reports that it has not landed yet"
    );
    assert!(
        tool.pending_matches(layer_id, topology_id),
        "the preparation has to be in flight, or this proves nothing"
    );

    tool.disarm();

    assert!(
        !tool.pending_matches(layer_id, topology_id),
        "disarming must abandon the in-flight preparation"
    );
    assert!(
        !tool.is_busy(),
        "an abandoned preparation must not keep the tool reading as busy"
    );
    assert!(
        tool.poll_preparation().is_none(),
        "an abandoned preparation must never be collected as a session"
    );
    assert!(
        tool.worker.is_none(),
        "so no worker is installed for a brush the operator has put down"
    );
}

fn retained_sample(origin_x: f32, break_before: bool) -> RetainedSculptSample {
    RetainedSculptSample {
        step: BrushRayStep {
            origin: [origin_x, 0.0, 5.0],
            direction: [0.0, 0.0, -1.0],
            near_mm: 0.0,
            far_mm: 10.0,
            clip_plane: None,
            radius_mm: 1.0,
            strength: 1.0,
            mode: BrushMode::Add,
            tip: SculptTip::Ball,
            axis: None,
            hold: false,
            preserve_skirt: false,
            at_ms: 0.0,
        },
        pointer: [origin_x, 0.0],
        break_before,
    }
}

fn empty_stroke() -> StrokeState {
    StrokeState {
        layer_id: SceneMesh::new(quad_mesh(None).expect("mesh")).id(),
        last_pointer: [0.0; 2],
        input_pointer: [0.0; 2],
        last_ray: None,
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    }
}

#[test]
fn adjacent_retained_samples_are_all_kept_in_order() {
    let mut stroke = empty_stroke();
    assert!(stroke.retain_sample(retained_sample(0.0, false)));
    assert!(stroke.retain_sample(retained_sample(0.5, false)));
    let pointers: Vec<[f32; 2]> = stroke
        .retained_samples
        .iter()
        .map(|sample| sample.pointer)
        .collect();
    assert_eq!(pointers, vec![[0.0, 0.0], [0.5, 0.0]]);
    assert_eq!(stroke.input_pointer, [0.5, 0.0]);
}

#[test]
fn a_full_retained_sample_queue_refuses_further_input() {
    let mut stroke = empty_stroke();
    while stroke.retained_samples.len() < MAX_RETAINED_SCULPT_SAMPLES {
        assert!(stroke.retain_sample(retained_sample(0.0, true)));
    }
    assert!(!stroke.retain_sample(retained_sample(0.0, true)));
    assert_eq!(stroke.retained_samples.len(), MAX_RETAINED_SCULPT_SAMPLES);
}

#[test]
fn toggling_a_tool_arms_it_and_toggling_again_disarms() {
    let mut tool = SculptTool::default();
    tool.toggle(SculptToolKind::AddRemove);
    assert_eq!(tool.armed, Some(SculptToolKind::AddRemove));
    tool.toggle(SculptToolKind::Smooth);
    assert_eq!(tool.armed, Some(SculptToolKind::Smooth));
    tool.toggle(SculptToolKind::Smooth);
    assert_eq!(tool.armed, None);
}

#[test]
fn finished_retired_preparation_is_not_in_progress() {
    let finished = thread::spawn(|| {});
    // The flag flips as the thread exits, and there is no event to wait for.
    while !finished.is_finished() {
        std::hint::spin_loop();
    }
    let mut tool = SculptTool::default();
    tool.retired_preparations.push(finished);
    assert!(
        !tool.preparation_in_progress(),
        "a retired preparation thread that has finished is not still running"
    );
}
