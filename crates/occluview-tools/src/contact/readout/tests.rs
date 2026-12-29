//! Tests for point readouts on a measured triangle.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use glam::{Affine3A, DVec3, Vec3};
use occluview_contact::{ContactReadingKind, NO_CONTACT_MM};
use occluview_core::{Mesh, SceneMesh, Vertex};
use occluview_geometry::triangle_barycentric_weights;

use super::*;
use crate::contact::test_fixtures::{scene_of, slab};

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
    let field = vec![NO_CONTACT_MM, NO_CONTACT_MM, NO_CONTACT_MM];
    let centroid = Vec3::new(1.0, 1.0, 0.0) / 3.0;
    assert!(field_value_at(&field, entry, 0, centroid).is_none());
}

#[test]
fn one_unmeasured_corner_with_weight_has_no_reading() {
    let scene = scene_of(vec![slab(0.0, 0.0)]);
    let entry = &scene.meshes()[0];
    let field = vec![0.0_f32, 0.2, NO_CONTACT_MM];
    let near_a = Vec3::new(0.05, 0.05, 0.0);
    assert!(
        field_value_at(&field, entry, 0, near_a).is_none(),
        "a corner with no measurement and non-zero weight must not turn into a gap"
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
    assert!(triangle_barycentric_weights(DVec3::ZERO, [DVec3::ZERO; 3]).is_none());
}

#[test]
fn the_reading_splits_gap_from_penetration_at_touch() {
    assert_eq!(
        reading_of(0.12).expect("a gap").kind,
        ContactReadingKind::Gap
    );
    assert_eq!(
        reading_of(-0.12).expect("a load").kind,
        ContactReadingKind::Penetration
    );
    assert!(
        reading_of(NO_CONTACT_MM).is_none(),
        "no opposing surface is not a gap of any size"
    );
    assert!(reading_of(f32::NAN).is_none());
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
        ContactReadingKind::Penetration,
        "the surface inside the other one reads a load"
    );
    assert_eq!(
        reading_of(lower).expect("a gap").kind,
        ContactReadingKind::Gap,
        "and the surface it is inside reads the matching clearance"
    );
}

#[test]
fn a_sliver_triangle_still_yields_a_reading() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::new(0.01, 0.0001, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let scene = scene_of(vec![mesh]);
    let entry = &scene.meshes()[0];
    let field = [0.0_f32, 0.1, 0.2];
    let centroid = Vec3::new(1.0 + 0.01, 0.0001, 0.0) / 3.0;
    assert!(
        field_value_at(&field, entry, 0, centroid).is_some_and(f32::is_finite),
        "a sliver is thin, not degenerate"
    );
}

#[test]
fn a_non_finite_readout_point_has_no_barycentric_coordinates() {
    assert!(triangle_barycentric_weights(DVec3::NAN, [DVec3::ZERO, DVec3::X, DVec3::Y]).is_none());
    let scene = scene_of(vec![slab(0.0, 0.0)]);
    let entry = &scene.meshes()[0];
    assert!(field_value_at(&[0.0, 0.1, 0.2], entry, 0, Vec3::INFINITY).is_none());
}

#[test]
fn a_thin_triangle_reads_the_midpoint_of_its_long_edge() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::new(0.001, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.001, 0.000_000_1, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let scene = scene_of(vec![mesh]);
    let entry = &scene.meshes()[0];
    let field = [0.0_f32, 0.2, 0.4];
    let midpoint_of_ab = Vec3::new(0.0005, 0.0, 0.0);
    let value = field_value_at(&field, entry, 0, midpoint_of_ab)
        .expect("a nondegenerate sliver triangle has barycentric weights");
    assert!(
        (value - 0.1).abs() < 1.0e-5,
        "the midpoint of edge AB has weights (0.5, 0.5, 0), so the field is 0.1, got {value}"
    );
}
