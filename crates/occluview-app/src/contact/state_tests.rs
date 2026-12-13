//! Tests for contact state, antagonist selection, and the pointer readout.

// Exact float comparisons are intentional: means of gradients and shared sentinels.
#![allow(
    clippy::expect_used,
    clippy::float_cmp,
    clippy::panic,
    clippy::unwrap_used
)]

use super::*;
use crate::contact::readout::barycentric;
use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};
use occluview_render::ContactFieldTexels;

#[test]
fn packed_contact_fields_respect_both_device_dimensions() {
    for limit in [1_u32, 2, 64] {
        for count in 1..=limit * limit {
            let width = contact_field_width(count as usize, limit).expect("field fits");
            assert!(
                width <= limit,
                "{count} texels: width {width} exceeds {limit}"
            );
            assert!(
                count.div_ceil(width) <= limit,
                "{count} texels exceed row limit"
            );
        }
        assert!(contact_field_width((limit * limit + 1) as usize, limit).is_none());
    }
}

/// A small triangle in a plane, at `z`, offset in x.
fn slab(z: f32, x: f32) -> Mesh {
    Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(x, 0.0, z)),
            Vertex::at(Vec3::new(x + 1.0, 0.0, z)),
            Vertex::at(Vec3::new(x, 1.0, z)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh")
}

fn request(id: u64, keys: ContactJobKeys, pair: ContactPair) -> ContactRequest {
    ContactRequest { id, keys, pair }
}

fn field(layer: SceneMeshId, value: f32) -> ContactLayerField {
    ContactLayerField {
        layer,
        signed_mm: Arc::new(vec![value; 3]),
        texels: Arc::new(ContactFieldTexels::new(vec![0, 0, 0, 0], 1, 1).expect("a 1x1 field")),
        revision: 1,
    }
}

fn scene_of(meshes: Vec<Mesh>) -> Scene {
    let mut scene = Scene::new();
    for mesh in meshes {
        scene.add(SceneMesh::new(mesh));
    }
    scene
}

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
fn choosing_another_antagonist_drops_the_measurement_it_replaces() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0), slab(9.0, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));

    assert!(state.set_antagonist(ids[2]), "the pair moved");
    assert!(
        !state.set_antagonist(ids[2]),
        "choosing the same layer twice changes nothing"
    );
    assert!(
        state.fields().is_empty(),
        "the previous pair's colours are dropped"
    );
    assert!(state.measured_keys().is_none());
    assert!(
        state.pending_request().is_none(),
        "and the viewer is not waiting for an answer about the previous pair"
    );
    assert_eq!(
        state.status(),
        Some(ContactStatus::Measuring),
        "the new pair is being measured, not left as the previous result"
    );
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
    let scene = scene_of(vec![slab(0.0, 0.0), slab(9.0, 0.0)]);
    let mut scene = scene;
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
fn a_display_change_produces_no_new_job_keys() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));
    assert!(state.set_load_mm(0.4), "the slider moved");
    assert!(
        state.set_mode(ContactMode::Approach),
        "the reading switched"
    );
    assert_eq!(
        state.measured_keys(),
        Some(keys),
        "neither the slider nor the reading may invalidate a measurement"
    );
    assert_eq!(state.load_mm(), ContactMode::Approach.law().load_mm);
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
fn a_reading_is_forgotten_when_a_scan_leaves_the_scene() {
    let mut scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let mut state = ContactState::default();
    state.open(ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    });
    assert!(state.forget_missing(&scene).is_empty(), "both are present");
    scene.remove(1);
    assert_eq!(state.forget_missing(&scene), vec![ids[0]]);
    assert!(!state.is_open());
}

#[test]
fn the_load_depth_is_clamped_to_the_panel_range() {
    let mut state = ContactState::default();
    state.set_load_mm(99.0);
    assert_eq!(state.load_mm(), LOAD_MAX_MM);
    state.set_load_mm(-1.0);
    assert_eq!(state.load_mm(), LOAD_MIN_MM);
    assert!(!state.set_load_mm(f64::NAN), "a NaN is not a depth");
    assert_eq!(state.load_mm(), LOAD_MIN_MM);
}

#[test]
fn opening_a_reading_resets_the_load_depth_to_the_law() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let mut state = ContactState::default();
    state.set_load_mm(0.55);
    state.open(ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    });
    assert_eq!(state.load_mm(), TIGHTNESS.load_mm);
}

#[test]
fn switching_the_reading_takes_its_own_load_depth() {
    let mut state = ContactState::default();
    assert!(state.set_mode(ContactMode::Approach));
    assert_eq!(state.load_mm(), CLINICAL.load_mm);
    assert_eq!(state.scale().law().id, "clinical");
}

#[test]
fn the_field_sentinel_is_one_number_in_both_crates() {
    assert_eq!(
        occluview_contact::FIELD_FAR_SENTINEL_MM,
        occluview_render::FIELD_FAR_SENTINEL_MM
    );
}

#[test]
fn the_stop_table_capacity_matches_the_shader_uniform() {
    assert_eq!(
        occluview_contact::MAX_CONTACT_STOPS,
        occluview_render::CONTACT_STOP_CAPACITY
    );
}

#[test]
fn contact_readout_refuses_extreme_triangle_indices() {
    let scene = scene_of(vec![slab(0.0, 0.0)]);
    let entry = &scene.meshes()[0];
    for triangle in [usize::MAX / 3, usize::MAX] {
        assert!(field_value_at(&[0.0, 0.1, 0.2], entry, triangle, Vec3::ZERO).is_none());
    }
}

#[test]
fn the_readout_interpolates_across_the_triangle() {
    let scene = scene_of(vec![slab(0.0, 0.0)]);
    let entry = &scene.meshes()[0];
    let field = vec![0.0_f32, 0.3, 0.6];
    let (a, b, c) = (
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    );
    let centroid = (a + b + c) / 3.0;
    let value = field_value_at(&field, entry, 0, centroid).expect("a measured triangle");
    assert!(
        (value - 0.3).abs() < 1.0e-5,
        "the centroid of a uniform gradient is the mean of its corners: {value}"
    );
    let at_a = field_value_at(&field, entry, 0, a).expect("a measured triangle");
    assert!(at_a.abs() < 1.0e-5, "corner a carries 0.0, got {at_a}");
}

#[test]
fn an_unmeasured_triangle_has_no_reading() {
    let scene = scene_of(vec![slab(0.0, 0.0)]);
    let entry = &scene.meshes()[0];
    let field = vec![
        occluview_contact::NO_CONTACT_MM,
        occluview_contact::NO_CONTACT_MM,
        occluview_contact::NO_CONTACT_MM,
    ];
    let centroid = Vec3::new(1.0, 1.0, 0.0) / 3.0;
    assert!(field_value_at(&field, entry, 0, centroid).is_none());
}

#[test]
fn one_unmeasured_corner_still_yields_a_reading() {
    let scene = scene_of(vec![slab(0.0, 0.0)]);
    let entry = &scene.meshes()[0];
    let field = vec![0.0_f32, 0.2, occluview_contact::NO_CONTACT_MM];
    let near_a = Vec3::new(0.05, 0.05, 0.0);
    let value = field_value_at(&field, entry, 0, near_a).expect("a reading");
    assert!(
        value.is_finite() && value < 0.2,
        "a corner with no measurement must not turn into a distance: {value}"
    );
}

#[test]
fn the_readout_follows_a_moved_layer() {
    let mut scene = scene_of(vec![slab(0.0, 0.0)]);
    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0));
    let entry = &scene.meshes()[0];
    let field = vec![0.0_f32, 0.3, 0.6];
    let moved_centroid = Vec3::new(10.0 + 1.0 / 3.0, 1.0 / 3.0, 0.0);
    let value = field_value_at(&field, entry, 0, moved_centroid).expect("a measured triangle");
    assert!((value - 0.3).abs() < 1.0e-5, "got {value}");
}

#[test]
fn a_degenerate_triangle_has_no_barycentric_coordinates() {
    assert!(barycentric(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO).is_none());
}

#[test]
fn the_reading_splits_gap_from_penetration_at_touch() {
    use occluview_contact::ContactReadingKind;
    assert_eq!(
        reading_of(0.12).expect("a gap").kind,
        ContactReadingKind::Gap
    );
    assert_eq!(
        reading_of(-0.12).expect("a load").kind,
        ContactReadingKind::Penetration
    );
    assert!(
        reading_of(occluview_contact::NO_CONTACT_MM).is_none(),
        "no opposing surface is not a gap of any size"
    );
    assert!(reading_of(f32::NAN).is_none());
}

#[test]
fn a_refusal_is_not_retried_until_something_changes() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    assert!(
        state.needs_measurement(keys),
        "a fresh reading has to measure"
    );

    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(
        !state.needs_measurement(keys),
        "a job already in flight must not be queued twice"
    );

    assert!(
        state.mark_failed(1, keys, ContactFailure::NoSurface),
        "the failure answers the request that was in flight"
    );
    assert!(
        !state.needs_measurement(keys),
        "a refusal must not be retried on the next frame"
    );

    // Changing the patch rule changes the keys, so it earns a retry.
    assert!(state.set_flatten_patches(true));
    let retry = contact_job_keys(&scene, pair, true).expect("a pair in the scene");
    assert!(state.needs_measurement(retry));

    state.mark_submitted(request(2, retry, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(2, retry, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));
    assert!(!state.needs_measurement(retry));
}

#[test]
fn a_reading_outside_the_painted_band_has_no_swatch_to_show() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    assert!(scale.is_painted(0.0));
    let [red, green, blue, alpha] = scale.color_at(0.0);
    assert_eq!([red, green, blue], [29, 78, 216], "the touch stop");
    assert_eq!(alpha, 255, "and it is fully painted there");
    // Outside the band the surface paints nothing.
    let gap = 0.3;
    assert!(
        !scale.is_painted(gap),
        "a 300 um gap is bare surface under the articulating-paper law"
    );
    assert_eq!(
        scale.color_at(gap),
        [0, 0, 0, 0],
        "an unpainted value carries no colour, which is why the chip must not \
         turn it into a black swatch"
    );
}

#[test]
fn the_unreadable_scan_status_names_the_right_scan() {
    assert_ne!(
        ContactStatus::SubjectUnusable.key(),
        ContactStatus::AntagonistUnusable.key()
    );
}

#[test]
fn only_a_refusal_offers_a_retry() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    assert!(!state.refused(), "a fresh reading is not a refusal");
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.0),
        ContactStats::default(),
    ));
    assert!(!state.refused(), "a reading that landed is not a refusal");
    state.status_override(ContactStatus::NoOverlap);
    assert!(
        !state.refused(),
        "two scans too far apart is an answer, not a failure"
    );
    state.status_override(ContactStatus::SubjectUnusable);
    assert!(
        !state.refused(),
        "a hidden scan is fixed by showing it, not by measuring again"
    );
    state.mark_submitted(request(9, keys, pair), ContactStatus::Measuring);
    assert!(state.mark_failed(9, keys, ContactFailure::WorkerFailed));
    assert!(state.refused(), "a job that produced nothing earns a retry");
}

#[test]
fn both_painted_arches_carry_their_own_reading() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.05, 0.0)]);
    let entries: Vec<&SceneMesh> = scene.meshes().iter().collect();
    let centroid = Vec3::new(1.0 / 3.0, 1.0 / 3.0, 0.0);
    let upper_field = vec![-0.05_f32; 3];
    let lower_field = vec![0.05_f32; 3];
    let Some(upper) = field_value_at(&upper_field, entries[0], 0, centroid) else {
        panic!("the upper surface carries a reading");
    };
    let Some(lower) = field_value_at(&lower_field, entries[1], 0, centroid) else {
        panic!("the lower surface carries a reading");
    };
    assert_eq!(
        reading_of(upper).expect("a load").kind,
        occluview_contact::ContactReadingKind::Penetration,
        "the surface inside the other one reads a load"
    );
    assert_eq!(
        reading_of(lower).expect("a gap").kind,
        occluview_contact::ContactReadingKind::Gap,
        "and the surface it is inside reads the matching clearance"
    );
}

#[test]
fn a_hand_drag_holds_the_reading_back_and_takes_the_marks_down() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request(1, keys, pair), ContactStatus::Measuring);
    assert!(state.store_measured(
        request(1, keys, pair),
        field(pair.subject, 0.0),
        field(pair.antagonist, 0.1),
        ContactStats::default(),
    ));
    assert_eq!(state.fields().len(), 2);

    state.hold_for_drag();
    assert!(
        state.fields().is_empty(),
        "the marks come down with the drag"
    );
    assert!(
        !state.needs_measurement(keys),
        "and nothing is measured while the scan is still moving"
    );
    assert_eq!(
        state.status(),
        Some(ContactStatus::Remeasuring),
        "the panel says why the map went away"
    );

    state.resume_after_drag();
    assert!(
        state.needs_measurement(keys),
        "when the drag ends the reading runs once against where the scan landed"
    );
}

#[test]
fn a_held_completion_is_refused_and_can_be_retried_after_the_drag() {
    let scene = scene_of(vec![slab(0.0, 0.0), slab(0.2, 0.0)]);
    let ids: Vec<SceneMeshId> = scene.meshes().iter().map(SceneMesh::id).collect();
    let pair = ContactPair {
        subject: ids[0],
        antagonist: ids[1],
    };
    let keys = contact_job_keys(&scene, pair, false).expect("a pair in the scene");
    let request = request(1, keys, pair);
    let mut state = ContactState::default();
    state.open(pair);
    state.mark_submitted(request, ContactStatus::Measuring);

    state.hold_for_drag();
    assert!(
        !state.store_measured(
            request,
            field(pair.subject, -0.05),
            field(pair.antagonist, 0.05),
            ContactStats::default(),
        ),
        "a matching late answer must not restore fields during a drag"
    );
    assert!(state.fields().is_empty());
    assert_eq!(state.pending_request(), Some(request));

    state.mark_answer_dropped(request.id, request.keys);
    assert!(state.pending_request().is_none());
    assert!(
        !state.needs_measurement(keys),
        "held state still blocks retries until the drag ends"
    );
    state.resume_after_drag();
    assert!(
        state.needs_measurement(keys),
        "dropping the held answer must leave the settled scene eligible for retry"
    );
}

/// A scan too large for the preferred row width widens its rows within the device limit.
#[test]
fn a_large_field_widens_its_rows_instead_of_overflowing_the_texture_limit() {
    let limit = crate::app_bootstrap::MAX_RENDER_TEXTURE_DIMENSION;

    assert_eq!(
        contact_field_width(1_115_757, limit),
        Some(CONTACT_FIELD_TEXTURE_WIDTH)
    );
    assert_eq!(contact_field_width(300, limit), Some(300));

    let huge = usize::try_from(limit).expect("limit fits usize") * 1024 + 1;
    let width = contact_field_width(huge, limit).expect("still packable");
    let rows = u32::try_from(huge).expect("fits").div_ceil(width);
    assert!(
        rows <= limit,
        "a {huge}-vertex field packed {width} wide is {rows} rows, over the {limit} limit"
    );
    assert!(width > CONTACT_FIELD_TEXTURE_WIDTH);

    assert_eq!(contact_field_width(usize::MAX, limit), None);
    assert_eq!(contact_field_width(0, limit), None);
}
