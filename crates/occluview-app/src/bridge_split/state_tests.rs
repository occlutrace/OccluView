use std::sync::Arc;

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, SceneMesh, Vertex};
use occluview_mesh_edit::BridgeSplitError;

use super::state::{
    clamp_bridge_split_kerf_mm, next_nonzero_session_id, BridgeSplitGuard,
    DEFAULT_BRIDGE_SPLIT_KERF_MM,
};
use super::test_fixtures::{
    planted_controller, sample_entry, sample_guard, sample_mesh, sample_pose, sample_result,
    sample_scene, sample_target, submit_scene_entry,
};
use super::{
    BridgeSplitController, BridgeSplitJobOutput, BridgeSplitMode, BridgeSplitSession,
    BridgeSplitTarget, BridgeSplitToolError, MAX_BRIDGE_SPLIT_KERF_MM, MIN_BRIDGE_SPLIT_KERF_MM,
};

#[test]
fn default_kerf_and_clamp_use_one_source_of_truth() {
    let session = BridgeSplitSession::default();
    assert_eq!(
        session.kerf_mm().to_bits(),
        DEFAULT_BRIDGE_SPLIT_KERF_MM.to_bits()
    );
    assert_eq!(DEFAULT_BRIDGE_SPLIT_KERF_MM.to_bits(), 0.05_f32.to_bits());
    assert_eq!(
        clamp_bridge_split_kerf_mm(-1.0).to_bits(),
        MIN_BRIDGE_SPLIT_KERF_MM.to_bits()
    );
    assert_eq!(
        clamp_bridge_split_kerf_mm(5.0).to_bits(),
        MAX_BRIDGE_SPLIT_KERF_MM.to_bits()
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            clamp_bridge_split_kerf_mm(value).to_bits(),
            DEFAULT_BRIDGE_SPLIT_KERF_MM.to_bits(),
            "a non-finite kerf must fall back to the default"
        );
    }
}

#[test]
fn session_id_increment_wraps_without_producing_zero() {
    assert_eq!(next_nonzero_session_id(0), 1);
    assert_eq!(next_nonzero_session_id(1), 2);
    assert_eq!(next_nonzero_session_id(u64::MAX), 1);
}

#[test]
fn session_request_uses_the_current_operator_disc_radius() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);
    assert!(
        session.plant(sample_pose(4.0)).is_some(),
        "a following session must plant the disc"
    );

    assert_eq!(
        session
            .current_request()
            .map(|request| request.disc_radius_mm.to_bits()),
        Some(4.0_f32.to_bits())
    );

    assert!(
        session.update_pose(sample_pose(12.0)).is_some(),
        "a planted session must accept a pose change"
    );
    assert_eq!(
        session
            .current_request()
            .map(|request| request.disc_radius_mm.to_bits()),
        Some(12.0_f32.to_bits())
    );
}

#[test]
fn start_captures_stable_target_without_scene_mutation() {
    let scene = sample_scene();
    let entry = &scene.meshes()[0];
    let original_id = entry.id();
    let original_topology = entry.mesh.topology_id();
    let original_transform = entry.transform;

    let mut session = BridgeSplitSession::default();
    session.start(BridgeSplitTarget::capture(entry));
    assert!(session.set_follow_pose(Some(sample_pose(7.0))));

    assert_eq!(session.mode(), BridgeSplitMode::Following);
    assert_eq!(session.target(), Some(BridgeSplitTarget::capture(entry)));
    assert_eq!(session.pose(), Some(sample_pose(7.0)));
    assert_eq!(scene.meshes()[0].id(), original_id);
    assert_eq!(scene.meshes()[0].mesh.topology_id(), original_topology);
    assert_eq!(scene.meshes()[0].transform, original_transform);
}

#[test]
fn submit_rejects_wrong_layer_even_with_matching_mesh_and_transform() {
    let entry = sample_entry();
    let mut controller = planted_controller(&entry);
    let wrong_layer = SceneMesh::new(entry.mesh.clone()).with_transform(entry.transform);
    assert_ne!(wrong_layer.id(), entry.id());
    assert_eq!(wrong_layer.mesh.topology_id(), entry.mesh.topology_id());
    assert_eq!(wrong_layer.transform, entry.transform);

    assert!(!submit_scene_entry(&mut controller, &wrong_layer));
}

#[test]
fn submit_rejects_wrong_topology_on_same_layer() {
    let entry = sample_entry();
    let mut controller = planted_controller(&entry);
    let mut wrong_topology = entry.clone();
    wrong_topology.mesh = Arc::new(sample_mesh());
    assert_eq!(wrong_topology.id(), entry.id());
    assert_ne!(wrong_topology.mesh.topology_id(), entry.mesh.topology_id());
    assert_eq!(wrong_topology.transform, entry.transform);

    assert!(!submit_scene_entry(&mut controller, &wrong_topology));
}

#[test]
fn submit_and_result_reject_position_edits_with_unchanged_topology() {
    let Ok(mesh) = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    ) else {
        panic!("missing triangle fixture");
    };
    let entry = SceneMesh::new(mesh);
    let mut controller = planted_controller(&entry);
    let Some(guard) = controller.session().current_guard() else {
        panic!("planted session must have a guard");
    };
    let mut vertices = entry.mesh.vertices().to_vec();
    vertices[0].position[2] += 0.5;
    let Some(sculpted) = entry.mesh.with_sculpted_vertices(vertices) else {
        panic!("position-only edit must preserve vertex count");
    };
    assert_eq!(sculpted.topology_id(), entry.mesh.topology_id());
    let mut changed = entry.clone();
    changed.mesh = Arc::new(sculpted);

    assert!(!submit_scene_entry(&mut controller, &changed));
    assert!(!controller.session_mut().apply_job_output(
        Some(BridgeSplitTarget::capture(&changed)),
        BridgeSplitJobOutput {
            guard,
            result: Ok(sample_result(8.0)),
        },
    ));
    assert!(!controller.session().can_apply());
}

#[test]
fn submit_rejects_wrong_transform_on_same_layer_and_topology() {
    let entry = sample_entry();
    let mut controller = planted_controller(&entry);
    let wrong_transform = entry
        .clone()
        .with_transform(Affine3A::from_translation(Vec3::new(1.0, 0.0, 0.0)));
    assert_eq!(wrong_transform.id(), entry.id());
    assert_eq!(wrong_transform.mesh.topology_id(), entry.mesh.topology_id());
    assert_ne!(wrong_transform.transform, entry.transform);

    assert!(!submit_scene_entry(&mut controller, &wrong_transform));
}

#[test]
fn direct_restart_same_target_rejects_prior_session_result() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);
    let Some(prior_guard) = session.plant(sample_pose(8.0)) else {
        panic!("a following session must plant the disc");
    };
    assert!(session.current_request().is_some());

    session.start(target);
    let Some(latest_guard) = session.plant(sample_pose(12.0)) else {
        panic!("a following session must plant the disc");
    };
    assert_eq!(prior_guard.generation, latest_guard.generation);
    assert_eq!(
        latest_guard.session_id,
        next_nonzero_session_id(prior_guard.session_id)
    );

    assert!(!session.apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard: prior_guard,
            result: Ok(sample_result(8.5)),
        },
    ));
    assert_eq!(session.mode(), BridgeSplitMode::PlantedPending);
    assert!(!session.can_apply());

    assert!(session.apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard: latest_guard,
            result: Ok(sample_result(12.5)),
        },
    ));
    assert!(session.can_apply());
}

#[test]
fn pose_and_thickness_changes_increment_generation_and_invalidate_apply() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);

    let Some(first_guard) = session.plant(sample_pose(8.0)) else {
        panic!("a following session must plant the disc");
    };
    assert_eq!(first_guard.generation, 1);
    assert_eq!(session.mode(), BridgeSplitMode::PlantedPending);

    assert!(session.apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard: first_guard,
            result: Ok(sample_result(9.0)),
        },
    ));
    assert!(session.can_apply());

    let Some(second_guard) = session.update_pose(sample_pose(10.0)) else {
        panic!("a planted session must accept a pose change");
    };
    assert_eq!(second_guard.session_id, first_guard.session_id);
    assert_eq!(second_guard.generation, 2);
    assert_eq!(session.mode(), BridgeSplitMode::PlantedPending);
    assert!(!session.can_apply());
    assert!(session.preview().is_none());

    let Some(third_guard) = session.set_kerf_mm(2.5) else {
        panic!("a planted session must accept a kerf change");
    };
    assert_eq!(third_guard.session_id, first_guard.session_id);
    assert_eq!(third_guard.generation, 3);
    assert_eq!(
        session.kerf_mm().to_bits(),
        MAX_BRIDGE_SPLIT_KERF_MM.to_bits()
    );
    assert_eq!(session.mode(), BridgeSplitMode::PlantedPending);
}

#[test]
fn only_latest_generation_becomes_ready() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);
    let Some(stale_guard) = session.plant(sample_pose(8.0)) else {
        panic!("a following session must plant the disc");
    };
    let Some(latest_guard) = session.update_pose(sample_pose(11.0)) else {
        panic!("a planted session must accept a pose change");
    };

    assert!(!session.apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard: stale_guard,
            result: Ok(sample_result(8.5)),
        },
    ));
    assert_eq!(session.mode(), BridgeSplitMode::PlantedPending);
    assert!(session.preview().is_none());

    assert!(session.apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard: latest_guard,
            result: Ok(sample_result(11.5)),
        },
    ));
    assert_eq!(session.mode(), BridgeSplitMode::PlantedReady);
    assert!(session.can_apply());
}

#[test]
fn stale_generation_layer_topology_and_transform_results_are_discarded() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);
    let Some(active_guard) = session.plant(sample_pose(8.0)) else {
        panic!("a following session must plant the disc");
    };

    let layer_mismatch = BridgeSplitTarget {
        layer_id: sample_entry().id(),
        ..target
    };
    assert!(!session.apply_job_output(
        Some(layer_mismatch),
        BridgeSplitJobOutput {
            guard: active_guard,
            result: Ok(sample_result(8.0)),
        },
    ));
    assert!(!session.apply_job_output(
        Some(BridgeSplitTarget {
            topology_id: target.topology_id.saturating_add(1),
            ..target
        }),
        BridgeSplitJobOutput {
            guard: active_guard,
            result: Ok(sample_result(8.0)),
        },
    ));
    let translated =
        sample_entry().with_transform(Affine3A::from_translation(Vec3::new(1.0, 0.0, 0.0)));
    assert!(!session.apply_job_output(
        Some(BridgeSplitTarget::capture(&translated)),
        BridgeSplitJobOutput {
            guard: active_guard,
            result: Ok(sample_result(8.0)),
        },
    ));
    assert!(!session.apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard: BridgeSplitGuard {
                session_id: active_guard.session_id,
                generation: active_guard.generation.saturating_sub(1),
                target,
            },
            result: Ok(sample_result(8.0)),
        },
    ));
    assert_eq!(session.mode(), BridgeSplitMode::PlantedPending);
    assert!(session.preview().is_none());
}

#[test]
fn warm_failure_blocks_pose_and_kerf_until_restart() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);
    assert!(session.plant(sample_pose(8.0)).is_some());
    let Some(guard) = session.warm_guard() else {
        panic!("a started session must have a warm guard");
    };
    assert!(session.apply_warm_failure(
        Some(target),
        guard,
        BridgeSplitToolError::WorkerStopped,
    ));
    assert_eq!(session.mode(), BridgeSplitMode::Failed);

    assert!(session.update_pose(sample_pose(9.0)).is_none());
    assert!(session.set_kerf_mm(0.5).is_none());
    assert_eq!(session.mode(), BridgeSplitMode::Failed);
    assert_eq!(session.pose(), Some(sample_pose(8.0)));
    assert!(!session.can_apply());

    session.start(target);
    assert_eq!(session.mode(), BridgeSplitMode::Following);
    assert!(session.failure().is_none());
    assert_eq!(
        session.kerf_mm().to_bits(),
        DEFAULT_BRIDGE_SPLIT_KERF_MM.to_bits()
    );
}

#[test]
fn warm_failure_latches_the_kerf_against_change() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);
    assert!(session.plant(sample_pose(8.0)).is_some());
    let Some(guard) = session.warm_guard() else {
        panic!("a started session must have a warm guard");
    };
    assert!(session.apply_warm_failure(
        Some(target),
        guard,
        BridgeSplitToolError::WorkerStopped,
    ));
    assert!(session.set_kerf_mm(0.5).is_none());
    assert_eq!(
        session.kerf_mm().to_bits(),
        DEFAULT_BRIDGE_SPLIT_KERF_MM.to_bits(),
        "a latched warm failure must not change the kerf"
    );
}

#[test]
fn preview_report_never_overwrites_the_placed_disc_radius() {
    let target = sample_target();
    let mut session = BridgeSplitSession::default();
    session.start(target);
    let Some(guard) = session.plant(sample_pose(6.0)) else {
        panic!("a following session must plant the disc");
    };

    assert!(session.apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard,
            result: Ok(sample_result(12.5)),
        },
    ));

    assert_eq!(session.mode(), BridgeSplitMode::PlantedReady);
    assert_eq!(session.generation(), 1);
    assert!(session.current_request().is_none());
    assert_eq!(session.preview().map(|preview| preview.guard), Some(guard));
    assert_eq!(
        session
            .preview()
            .map(|preview| preview.result.report.disc_radius_mm.to_bits()),
        Some(12.5_f32.to_bits())
    );
    assert_eq!(
        session.pose().map(|pose| pose.radius_mm.to_bits()),
        Some(6.0_f32.to_bits())
    );
}

#[test]
fn public_shapes_are_constructible_for_app_wiring() {
    let _ = (
        BridgeSplitController::default(),
        BridgeSplitMode::Off,
        BridgeSplitToolError::Kernel(BridgeSplitError::NoIntersection),
        BridgeSplitJobOutput {
            guard: sample_guard(1, 1, sample_target()),
            result: Ok(sample_result(7.0)),
        },
    );
}
