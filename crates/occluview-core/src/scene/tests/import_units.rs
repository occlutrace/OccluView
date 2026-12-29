//! Tests for scene mesh unit interpretation and confirmation.

use glam::{Affine3A, Quat, Vec3};

use crate::mesh::{Mesh, Vertex};
use crate::test_support::simple_triangle_mesh;
use crate::units::{SourceUnit, UnitConfidence, UnitInterpretation};

use super::*;

#[test]
fn unit_confirmation_rewrites_the_mesh_in_millimeters_and_keeps_the_placement() {
    let placement = Affine3A::from_rotation_translation(
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        Vec3::new(7.0, 8.0, 9.0),
    );
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation::ambiguous_gltf())
        .with_transform(placement);
    let metre_geometry = entry.mesh.geometry_id();
    let metre_topology = entry.mesh.topology_id();

    assert!(entry.confirm_import_units(SourceUnit::Meters));
    assert_eq!(entry.transform, placement);
    assert_eq!(entry.mesh.vertices()[1].position, [1000.0, 0.0, 0.0]);
    assert_eq!(entry.mesh.bbox().max, Vec3::new(1000.0, 1000.0, 0.0));
    assert_ne!(entry.mesh.geometry_id(), metre_geometry);
    assert_ne!(entry.mesh.topology_id(), metre_topology);
    assert_eq!(entry.import_units().scale_to_mm, 1000.0);
    assert_eq!(
        entry.import_units().confidence,
        UnitConfidence::ConfirmedByOperator
    );
    let world = entry
        .transform
        .transform_point3(Vec3::from_array(entry.mesh.vertices()[1].position));
    assert!((world - Vec3::new(7.0, 1008.0, 9.0)).length() < 1e-3);
    assert_eq!(entry.import_bbox().max.x, 1.0);
    assert!(!entry.confirm_import_units(SourceUnit::Meters));
}

#[test]
fn unit_confirmation_refuses_a_non_finite_stored_scale() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation {
            scale_to_mm: f32::NAN,
            ..UnitInterpretation::ambiguous_gltf()
        });
    let transform = entry.transform;

    assert!(!entry.confirm_import_units(SourceUnit::Meters));
    assert_eq!(entry.transform, transform);
    assert_eq!(entry.import_units().confidence, UnitConfidence::Ambiguous);
}

#[test]
fn unit_confirmation_refuses_a_rescale_that_overflows_the_bounds() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(f32::MAX, 0.0, 0.0)),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let mut entry = SceneMesh::new(mesh).with_import_units(UnitInterpretation::ambiguous_gltf());
    let transform = entry.transform;

    assert!(!entry.confirm_import_units(SourceUnit::Meters));
    assert_eq!(entry.transform, transform);
    assert_eq!(entry.import_units().confidence, UnitConfidence::Ambiguous);
}

#[test]
fn unit_confirmation_refuses_assumed_millimeters_and_a_unitless_request() {
    let mut assumed = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation::assumed_millimeters());
    let transform = assumed.transform;
    assert!(!assumed.confirm_import_units(SourceUnit::Meters));
    assert_eq!(assumed.transform, transform);
    assert_eq!(
        assumed.import_units().confidence,
        UnitConfidence::AssumedMillimeters
    );

    let mut ambiguous = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation::ambiguous_gltf());
    let transform = ambiguous.transform;
    assert!(!ambiguous.confirm_import_units(SourceUnit::Unitless));
    assert_eq!(ambiguous.transform, transform);
    assert_eq!(
        ambiguous.import_units().confidence,
        UnitConfidence::Ambiguous
    );
}

#[test]
fn unit_confirmation_rescales_from_one_confirmed_unit_to_another() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation::ambiguous_gltf());

    assert!(entry.confirm_import_units(SourceUnit::Meters));
    assert!(entry.confirm_import_units(SourceUnit::Millimeters));
    assert_eq!(entry.import_units().scale_to_mm, 1.0);
    assert_eq!(
        entry.import_units().confidence,
        UnitConfidence::ConfirmedByOperator
    );
    assert!((entry.mesh.vertices()[1].position[0] - 1.0).abs() < 1e-6);
}

#[test]
fn unit_confirmation_refuses_zero_and_negative_stored_scales() {
    for bad_scale in [0.0_f32, -1.0_f32] {
        let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_import_units(UnitInterpretation {
                scale_to_mm: bad_scale,
                ..UnitInterpretation::ambiguous_gltf()
            });
        let transform = entry.transform;

        assert!(!entry.confirm_import_units(SourceUnit::Meters));
        assert_eq!(entry.transform, transform);
        assert_eq!(entry.import_units().confidence, UnitConfidence::Ambiguous);
    }
}

#[test]
fn import_bounds_fall_back_to_the_current_mesh_bounds() {
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let bounds = entry.import_bbox();
    assert_eq!(bounds.min, Vec3::ZERO);
    assert_eq!(bounds.max, Vec3::new(1.0, 1.0, 0.0));
}
