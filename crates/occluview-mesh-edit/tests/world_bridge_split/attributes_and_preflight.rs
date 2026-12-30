//! Attribute preservation and import-normalization preflight tests.

use std::sync::Arc;

use glam::{Affine3A, Quat, Vec3};
use occluview_core::{Mesh, MeshTexture, Vertex};
use occluview_mesh_edit::{
    BridgeSplitError, CoreBridgeSplitError, bridge_split_mesh_in_world,
    bridge_split_prepared_mesh_in_world, normalize_bridge_split_input, prepare_bridge_split_source,
};

use super::{
    assert_winding_matches_normals, cube_with_structural_nonmanifold_face, request,
    split_after_bridge_normalization, textured_cube,
};
use crate::common::{dense_octahedron_with_tetrahedron_debris, world_gap};

#[test]
fn names_texture_colors_and_uvs_are_preserved_for_both_parts() {
    let source = textured_cube();
    let result =
        bridge_split_mesh_in_world(&source, Affine3A::IDENTITY, request(Vec3::ZERO, Vec3::X))
            .expect("split");
    assert!(result.report.parts_closed);

    assert_eq!(result.part_a.name(), Some("Bridge - Part A"));
    assert_eq!(result.part_b.name(), Some("Bridge - Part B"));
    for part in [&result.part_a, &result.part_b] {
        assert!(part.has_vertex_colors());
        assert!(part.has_uvs());
        let texture = part.texture().expect("texture preserved");
        assert_eq!((texture.width(), texture.height()), (2, 1));
        assert_eq!(texture.rgba(), vec![255, 0, 0, 255, 0, 255, 0, 255]);
    }
}

#[test]
fn explicit_texture_is_preserved_even_when_every_uv_is_zero() {
    let source = textured_cube();
    let vertices = source
        .vertices()
        .iter()
        .map(|vertex| Vertex {
            uv: [0.0, 0.0],
            ..*vertex
        })
        .collect();
    let mut zero_uv = Mesh::new(
        Some("Zero UV Bridge".to_string()),
        vertices,
        source.indices().to_vec(),
    )
    .expect("zero UV cube");
    zero_uv.set_texture(MeshTexture::white_1x1());

    let result =
        bridge_split_mesh_in_world(&zero_uv, Affine3A::IDENTITY, request(Vec3::ZERO, Vec3::X))
            .expect("split");
    assert!(result.report.parts_closed);
    assert!(result.part_a.texture().is_some());
    assert!(result.part_b.texture().is_some());
}

#[test]
fn prepared_source_is_reusable_for_a_second_placement() {
    let source = Arc::new(textured_cube());
    let prepared = prepare_bridge_split_source(Arc::clone(&source), Affine3A::IDENTITY)
        .expect("prepared bridge source");
    let first = bridge_split_prepared_mesh_in_world(
        &prepared,
        Affine3A::IDENTITY,
        request(Vec3::ZERO, Vec3::X),
    )
    .expect("first placement");
    let transform =
        Affine3A::from_rotation_translation(Quat::from_rotation_z(0.4), Vec3::new(3.0, -2.0, 1.0));
    let center = transform.transform_point3(Vec3::ZERO);
    let normal = transform.transform_vector3(Vec3::X).normalize();
    let second = bridge_split_prepared_mesh_in_world(&prepared, transform, request(center, normal))
        .expect("second placement");

    assert!(first.report.parts_closed);
    assert!(second.report.parts_closed);
    assert!((world_gap(&first, Affine3A::IDENTITY, Vec3::ZERO, Vec3::X) - 0.05).abs() < 1e-4);
    assert!((world_gap(&second, transform, center, normal) - 0.05).abs() < 1e-4);
}

#[test]
fn bridge_split_normalizes_redundant_degenerate_import_faces_before_cutting() {
    let source = textured_cube();
    let mut indices = source.indices().to_vec();
    indices.extend([0, 0, 1]);
    let mut degenerate_source = Mesh::new(
        Some("Bridge with import residue".to_string()),
        source.vertices().to_vec(),
        indices,
    )
    .expect("mesh accepts indexed import data");
    degenerate_source.set_texture(source.texture().expect("fixture texture").clone());

    let result = split_after_bridge_normalization(&degenerate_source);

    assert!((world_gap(&result, Affine3A::IDENTITY, Vec3::ZERO, Vec3::X) - 0.05).abs() < 1e-5);
    assert_winding_matches_normals(&result.part_a);
    assert_winding_matches_normals(&result.part_b);
    for part in [&result.part_a, &result.part_b] {
        assert!(part.has_vertex_colors());
        assert!(part.has_uvs());
        assert!(part.texture().is_some());
    }
}

#[test]
fn bridge_split_normalization_leaves_healthy_sources_on_the_fast_path() {
    let clean = textured_cube();
    assert!(
        normalize_bridge_split_input(&clean)
            .expect("healthy bridge input")
            .is_none()
    );
}

#[test]
fn bridge_split_discards_duplicate_import_faces_before_cutting() {
    let source = textured_cube();
    let mut indices = source.indices().to_vec();
    indices.extend_from_slice(&source.indices()[..3]);
    let duplicate_face_source = Mesh::new(
        Some("Bridge with duplicate import face".to_string()),
        source.vertices().to_vec(),
        indices,
    )
    .expect("mesh accepts indexed import data");

    let result = split_after_bridge_normalization(&duplicate_face_source);

    assert!((world_gap(&result, Affine3A::IDENTITY, Vec3::ZERO, Vec3::X) - 0.05).abs() < 1e-5);
    assert_winding_matches_normals(&result.part_a);
    assert_winding_matches_normals(&result.part_b);
}

#[test]
fn bridge_split_closes_tiny_import_holes_before_cutting() {
    let source = textured_cube();
    let mut indices = source.indices().to_vec();
    indices.drain(..3);
    let vertices = source
        .vertices()
        .iter()
        .map(|vertex| Vertex {
            position: (Vec3::from_array(vertex.position) * 0.1).to_array(),
            ..*vertex
        })
        .collect();
    let tiny_hole_source = Mesh::new(
        Some("Bridge with tiny import hole".to_string()),
        vertices,
        indices,
    )
    .expect("mesh accepts indexed import data");

    let result = split_after_bridge_normalization(&tiny_hole_source);

    assert!((world_gap(&result, Affine3A::IDENTITY, Vec3::ZERO, Vec3::X) - 0.05).abs() < 1e-5);
    assert_winding_matches_normals(&result.part_a);
    assert_winding_matches_normals(&result.part_b);
}

#[test]
fn bridge_split_normalization_refuses_large_open_rims() {
    let source = textured_cube();
    let mut indices = source.indices().to_vec();
    indices.drain(..3);
    let large_hole_source = Mesh::new(
        Some("Bridge with large import hole".to_string()),
        source.vertices().to_vec(),
        indices,
    )
    .expect("mesh accepts indexed import data");

    assert!(matches!(
        normalize_bridge_split_input(&large_hole_source),
        Err(CoreBridgeSplitError::Kernel(
            BridgeSplitError::OpenOrNonManifold { .. }
        ))
    ));
}

/// The 2 mm import limit is a physical length: the same cube stored in meters behind a
/// ×1000 placement keeps its 6.8 mm opening and still loses a 0.68 mm pinhole.
#[test]
fn bridge_split_measures_import_rims_in_millimeters_for_a_metre_source() {
    let source = textured_cube();
    let mut indices = source.indices().to_vec();
    indices.drain(..3);
    let stored = |size: f32| {
        let vertices = source
            .vertices()
            .iter()
            .map(|vertex| Vertex {
                position: (Vec3::from_array(vertex.position) * size).to_array(),
                ..*vertex
            })
            .collect();
        Mesh::new(None, vertices, indices.clone()).expect("open cube")
    };
    let metres = Affine3A::from_scale(Vec3::splat(1000.0));

    for (size_mm, closed) in [(1.0, false), (0.1, true)] {
        let in_millimeters = bridge_split_mesh_in_world(
            &stored(size_mm),
            Affine3A::IDENTITY,
            request(Vec3::ZERO, Vec3::X),
        )
        .expect("millimeter source");
        let in_metres = bridge_split_mesh_in_world(
            &stored(size_mm * 0.001),
            metres,
            request(Vec3::ZERO, Vec3::X),
        )
        .expect("metre source");

        assert_eq!(in_millimeters.report.parts_closed, closed);
        assert_eq!(in_metres.report, in_millimeters.report);
    }
}

#[test]
fn bridge_split_uses_surface_fallback_for_large_open_rims() {
    let source = textured_cube();
    let mut indices = source.indices().to_vec();
    indices.drain(..3);
    let large_hole_source = Mesh::new(
        Some("Open dental surface".to_string()),
        source.vertices().to_vec(),
        indices,
    )
    .expect("mesh accepts indexed surface data");

    let result = bridge_split_mesh_in_world(
        &large_hole_source,
        Affine3A::IDENTITY,
        request(Vec3::ZERO, Vec3::X),
    )
    .expect("open surface still gets a non-destructive split");

    assert!(!result.report.parts_closed);
    assert!(!result.part_a.indices().is_empty());
    assert!(!result.part_b.indices().is_empty());
}

#[test]
fn bridge_split_reorients_inconsistent_import_faces_before_cutting() {
    let source = textured_cube();
    let mut indices = source.indices().to_vec();
    indices.swap(0, 1);
    let inconsistent_source = Mesh::new(
        Some("Bridge with inconsistent import winding".to_string()),
        source.vertices().to_vec(),
        indices,
    )
    .expect("mesh accepts indexed import data");

    let result = split_after_bridge_normalization(&inconsistent_source);

    assert!((world_gap(&result, Affine3A::IDENTITY, Vec3::ZERO, Vec3::X) - 0.05).abs() < 1e-5);
    assert_winding_matches_normals(&result.part_a);
    assert_winding_matches_normals(&result.part_b);
}

#[test]
fn bridge_split_normalization_never_deletes_a_valid_closed_component() {
    let source = dense_octahedron_with_tetrahedron_debris();

    assert!(matches!(
        normalize_bridge_split_input(&source),
        Err(CoreBridgeSplitError::Kernel(
            BridgeSplitError::DisconnectedInput { .. }
        ))
    ));
}

#[test]
fn bridge_split_normalization_refuses_structural_nonmanifold_surgery() {
    let nonmanifold_source = cube_with_structural_nonmanifold_face();

    assert!(matches!(
        normalize_bridge_split_input(&nonmanifold_source),
        Err(CoreBridgeSplitError::Kernel(
            BridgeSplitError::OpenOrNonManifold { .. }
        ))
    ));
}

#[test]
fn bridge_split_attempts_surface_fallback_after_structural_preflight_refusal() {
    let nonmanifold_source = cube_with_structural_nonmanifold_face();

    let result = bridge_split_mesh_in_world(
        &nonmanifold_source,
        Affine3A::IDENTITY,
        request(Vec3::ZERO, Vec3::X),
    )
    .expect("surface fallback must still attempt the split");

    assert!(!result.report.parts_closed);
    assert!(result.part_a.triangle_count() > 0);
    assert!(result.part_b.triangle_count() > 0);
}

#[test]
fn bridge_split_normalization_refuses_near_coincident_cracks() {
    let source = textured_cube();
    let mut vertices = source.vertices().to_vec();
    let cracked_vertex = u32::try_from(vertices.len()).expect("small fixture");
    let mut duplicate = vertices[0];
    duplicate.position[0] += 1.0e-5;
    vertices.push(duplicate);
    let mut indices = source.indices().to_vec();
    indices[0] = cracked_vertex;
    let cracked_source = Mesh::new(Some("Near crack".to_string()), vertices, indices)
        .expect("mesh accepts indexed import data");

    assert!(matches!(
        normalize_bridge_split_input(&cracked_source),
        Err(CoreBridgeSplitError::Kernel(
            BridgeSplitError::OpenOrNonManifold { .. }
        ))
    ));
}

/// A rim is as long as its edges are in millimeters, whichever axis the placement stretches.
#[test]
fn bridge_split_measures_an_import_rim_along_its_own_edges() {
    let source = textured_cube();
    let open_cube = |removed: usize| {
        let mut indices = source.indices().to_vec();
        indices.drain(removed * 3..removed * 3 + 3);
        let vertices = source
            .vertices()
            .iter()
            .map(|vertex| Vertex {
                position: (Vec3::from_array(vertex.position) * 0.1).to_array(),
                ..*vertex
            })
            .collect();
        Mesh::new(None, vertices, indices).expect("open cube")
    };
    let closed = |mesh: &Mesh, z_stretch: f32| {
        bridge_split_mesh_in_world(
            mesh,
            Affine3A::from_scale(Vec3::new(1.0, 1.0, z_stretch)),
            request(Vec3::ZERO, Vec3::X),
        )
        .expect("split")
        .report
        .parts_closed
    };

    // Missing from the face z = const: its edges keep 0.2 + 0.2 + 0.283 = 0.683 mm under a z
    // stretch, inside the 2 mm limit.
    assert!(closed(&open_cube(0), 4.0));
    // Missing from the face y = const: under z times 5 its rim is 0.2 + 1.0 + 1.020 = 2.22 mm.
    assert!(!closed(&open_cube(4), 5.0));
}
