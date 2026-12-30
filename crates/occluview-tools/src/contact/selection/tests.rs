//! Tests for antagonist selection and job keys.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, SceneMesh, SceneMeshId, Vertex};

use super::*;
use crate::contact::state::ContactPair;
use crate::contact::test_fixtures::{scene_of, slab};

#[test]
fn the_antagonist_is_the_only_other_surface_when_there_is_one() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(1.0, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    assert_eq!(antagonist_for(&scene, ids[0]), Some(ids[1]));
    assert_eq!(antagonist_for(&scene, ids[1]), Some(ids[0]));
}

#[test]
fn the_antagonist_is_the_nearest_surface_not_merely_another_one() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0), slab(9.0, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    assert_eq!(antagonist_for(&scene, ids[0]), Some(ids[1]));
}

#[test]
fn the_candidates_are_ordered_nearest_first_and_the_pick_leads_them() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0), slab(9.0, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();

    assert_eq!(
        antagonist_candidates(&scene, ids[0]),
        vec![ids[1], ids[2]],
        "nearest first, then the far one"
    );
    assert_eq!(
        antagonist_for(&scene, ids[0]),
        antagonist_candidates(&scene, ids[0]).first().copied(),
        "the automatic pick is the head of the list the operator is shown"
    );

    // Equal distances resolve by id, so the order is deterministic.
    let tied = scene_of(vec![slab(0.0, 0.0), slab(1.0, 0.0), slab(-1.0, 0.0)]);
    let tied_ids: Vec<SceneMeshId> = tied.meshes().iter().map(SceneMesh::id).collect();
    let mut expected = vec![tied_ids[1], tied_ids[2]];
    expected.sort();
    assert_eq!(antagonist_candidates(&tied, tied_ids[0]), expected);
}

#[test]
fn a_surface_without_triangles_is_not_a_candidate() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0), slab(9.0, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let bare = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.05)),
            Vertex::at(Vec3::new(1.0, 0.0, 0.05)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.05)),
        ],
        Vec::new(),
    )
    .expect("vertices without faces");
    scene.add(SceneMesh::new(bare));
    let bare_id = scene.meshes()[3].id();

    let candidates = antagonist_candidates(&scene, ids[0]);
    assert!(
        !candidates.contains(&bare_id),
        "a layer with no triangles cannot be measured against"
    );
    assert_eq!(candidates, vec![ids[1], ids[2]]);
}

#[test]
fn a_hidden_scan_is_never_the_antagonist() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0), slab(9.0, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    scene.meshes_mut()[1].visible = false;
    assert_eq!(antagonist_for(&scene, ids[0]), Some(ids[2]));
}

#[test]
fn a_point_cloud_is_never_the_antagonist() {
    let cloud = Mesh::point_cloud(None, vec![Vertex::at(Vec3::ZERO)]);
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(9.0, 0.0)]);
    scene.add(SceneMesh::new(cloud));
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    assert_eq!(antagonist_for(&scene, ids[0]), Some(ids[1]));
}

#[test]
fn a_lone_scan_cannot_be_read() {
    let scene = scene_of(vec![slab(0.0, 0.0)]);
    let id = scene.meshes()[0].id();
    assert!(!can_read_contacts(&scene, id));
    assert_eq!(antagonist_for(&scene, id), None);
}

#[test]
fn a_hidden_subject_cannot_be_read() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let id = scene.meshes()[0].id();
    scene.meshes_mut()[0].visible = false;
    assert!(!can_read_contacts(&scene, id));
}

#[test]
fn moving_a_scan_produces_new_job_keys() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let before = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    scene.meshes_mut()[1].transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, 0.5));
    let after = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    assert_ne!(before, after, "a pose change must re-measure");
}

#[test]
fn the_patch_rule_is_part_of_the_measurement_identity() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    assert_ne!(
        contact_job_keys(&scene, pair, false),
        contact_job_keys(&scene, pair, true)
    );
}

#[test]
fn a_triangle_less_subject_has_no_candidates() {
    let mut scene = scene_of(vec![slab(1.0, 0.0)]);
    let candidate = scene.meshes()[0].id();
    let bare = Mesh::new(None, Vec::new(), Vec::new()).expect("empty mesh");
    scene.add(SceneMesh::new(bare));
    let subject = scene.meshes()[1].id();
    assert!(antagonist_candidates(&scene, subject).is_empty());
    assert_eq!(antagonist_for(&scene, subject), None);
    assert!(!can_read_contacts(&scene, subject));
    assert!(!antagonist_candidates(&scene, subject).contains(&candidate));
}

#[test]
fn a_non_finite_transform_cannot_join_a_contact_measurement() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::NAN);
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    assert!(antagonist_candidates(&scene, ids[0]).is_empty());
    assert!(!is_measurable_surface(&scene, ids[0]));
    assert!(!can_read_contacts(&scene, ids[0]));
    assert_eq!(contact_job_keys(&scene, pair, false), None);
}

#[test]
fn world_center_of_a_finite_box_far_from_origin_stays_finite() {
    let mut scene = scene_of(vec![slab(0.0, 0.0)]);
    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::splat(2.0e38));
    let entry = &scene.meshes()[0];
    assert_eq!(
        world_center(entry),
        Vec3::splat(2.0e38),
        "every transformed corner sits at 2e38 mm, so the box center is 2e38 mm"
    );
}
