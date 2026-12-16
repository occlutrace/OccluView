//! Tests for geometry cache reuse and transform keys.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use glam::{Affine3A, Vec3};

use occluview_core::{SceneMesh, test_support::simple_triangle_mesh};

use super::{AlignGeometry, PaintedVertexCache, SLOTS, transform_key};

#[test]
fn unchanged_geometry_is_handed_out_without_being_rebuilt() {
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mut cache = AlignGeometry::default();
    let first = cache.local_positions(&entry);
    let second = cache.local_positions(&entry);
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "a repeat submit must share the array, not build a second one"
    );
    assert!(std::sync::Arc::ptr_eq(
        &cache.indices(&entry),
        &cache.indices(&entry)
    ));
}

#[test]
fn moving_a_layer_rebuilds_its_world_positions() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mut cache = AlignGeometry::default();
    let before = cache.world_positions(&entry);
    entry.transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, 5.0));
    let after = cache.world_positions(&entry);
    assert!(!std::sync::Arc::ptr_eq(&before, &after));
    assert_eq!(after[2], 5.0, "the array must carry the new pose");
    // The earlier pose stays remembered, so undoing a drag is free too.
    entry.transform = Affine3A::IDENTITY;
    assert!(
        std::sync::Arc::ptr_eq(&before, &cache.world_positions(&entry)),
        "returning to the earlier pose must reuse its cached array"
    );
}

#[test]
fn a_fifth_pose_evicts_the_oldest_world_array() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mut cache = AlignGeometry::default();
    let first = cache.world_positions(&entry);
    for z in [1.0, 2.0, 3.0, 4.0] {
        entry.transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, z));
        cache.world_positions(&entry);
    }
    assert_eq!(cache.world.len(), SLOTS, "the pose cache outgrew its slots");

    entry.transform = Affine3A::IDENTITY;
    assert!(
        !std::sync::Arc::ptr_eq(&first, &cache.world_positions(&entry)),
        "an evicted pose must be rebuilt, not handed out from another slot"
    );
}

#[test]
fn poses_that_differ_anywhere_key_differently() {
    let base = Affine3A::from_translation(Vec3::new(1.0, 2.0, 3.0));
    assert_ne!(transform_key(base), transform_key(Affine3A::IDENTITY));

    let rotated = Affine3A::from_rotation_translation(
        glam::Quat::from_rotation_z(0.3),
        Vec3::new(1.0, 2.0, 3.0),
    );
    assert_ne!(
        transform_key(base),
        transform_key(rotated),
        "a rotation must change the key, or a rotated layer reuses the \
         positions cached for its unrotated pose"
    );

    let scaled = Affine3A::from_scale_rotation_translation(
        Vec3::splat(1.5),
        glam::Quat::IDENTITY,
        Vec3::new(1.0, 2.0, 3.0),
    );
    assert_ne!(
        transform_key(base),
        transform_key(scaled),
        "so must a scale"
    );

    let nudged = Affine3A::from_translation(Vec3::new(1.0, 2.0, 3.001));
    assert_ne!(
        transform_key(base),
        transform_key(nudged),
        "and a millimetre of translation"
    );
}

#[test]
fn repainting_changes_only_the_colour() {
    let mesh = simple_triangle_mesh(None).expect("valid mesh");
    let mut painted = PaintedVertexCache::default();
    let colors = vec![[1u8, 2, 3, 255]; 3];
    let vertices = painted.repaint(&mesh, &colors).expect("a repaint");
    for (before, after) in mesh.vertices().iter().zip(vertices) {
        assert_eq!(before.position, after.position);
        assert_eq!(before.normal, after.normal);
        assert_eq!(before.uv, after.uv);
        assert_eq!(after.color, [1, 2, 3, 255]);
    }
}

#[test]
fn a_map_of_the_wrong_length_is_refused() {
    let mut painted = PaintedVertexCache::default();
    assert!(
        painted
            .repaint(
                &simple_triangle_mesh(None).expect("valid mesh"),
                &[[0, 0, 0, 255]; 2]
            )
            .is_none()
    );
}

#[test]
fn a_sparse_patch_with_an_invalid_vertex_id_is_refused() {
    let mesh = simple_triangle_mesh(None).expect("valid mesh");
    let mut painted = PaintedVertexCache::default();
    let colors = [[1, 2, 3, 255]; 3];
    painted.repaint(&mesh, &colors).expect("a repaint");
    let invalid = u32::try_from(mesh.vertices().len()).expect("small test mesh fits u32");
    assert!(
        painted.patch(&mesh, &colors, &[invalid]).is_none(),
        "a patch must not report success after silently skipping an invalid id"
    );
}

#[test]
fn a_patch_rewrites_only_the_vertices_it_lists() {
    let mesh = simple_triangle_mesh(None).expect("valid mesh");
    let mut painted = PaintedVertexCache::default();
    let base = vec![[10u8, 20, 30, 255]; 3];
    painted.repaint(&mesh, &base).expect("a repaint");
    let patched = vec![[1u8, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255]];
    let vertices = painted.patch(&mesh, &patched, &[1]).expect("a patch");
    assert_eq!(
        vertices[0].color, base[0],
        "an unlisted vertex was repainted"
    );
    assert_eq!(
        vertices[1].color, patched[1],
        "the listed vertex kept its old color"
    );
    assert_eq!(
        vertices[2].color, base[2],
        "an unlisted vertex was repainted"
    );
}

#[test]
fn both_scans_keep_a_painted_buffer_at_once() {
    let moving = simple_triangle_mesh(Some("moving")).expect("valid mesh");
    let fixed = simple_triangle_mesh(Some("fixed")).expect("valid mesh");
    let mut painted = PaintedVertexCache::default();
    let moving_colors = [[1u8, 2, 3, 255]; 3];
    let fixed_colors = [[4u8, 5, 6, 255]; 3];

    painted.repaint(&moving, &moving_colors).expect("a repaint");
    painted.repaint(&fixed, &fixed_colors).expect("a repaint");

    assert!(
        painted.has_slot_for(&moving, 3) && painted.has_slot_for(&fixed, 3),
        "the second scan displaced the first scan's painted buffer"
    );
    let moving_vertices = painted
        .patch(&moving, &moving_colors, &[0])
        .expect("a patch");
    assert_eq!(
        moving_vertices[2].color, moving_colors[2],
        "the moving scan's buffer was overwritten"
    );
    let fixed_vertices = painted.patch(&fixed, &fixed_colors, &[0]).expect("a patch");
    assert_eq!(
        fixed_vertices[1].color, fixed_colors[1],
        "the two painted buffers collided"
    );
}

#[test]
fn a_reused_pose_survives_the_next_eviction() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mut cache = AlignGeometry::default();
    let first = cache.world_positions(&entry);
    for z in [1.0, 2.0, 3.0] {
        entry.transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, z));
        cache.world_positions(&entry);
    }
    entry.transform = Affine3A::IDENTITY;
    assert!(std::sync::Arc::ptr_eq(
        &first,
        &cache.world_positions(&entry)
    ));

    entry.transform = Affine3A::from_translation(Vec3::new(0.0, 0.0, 4.0));
    cache.world_positions(&entry);
    entry.transform = Affine3A::IDENTITY;
    assert!(
        std::sync::Arc::ptr_eq(&first, &cache.world_positions(&entry)),
        "reusing a cached pose did not refresh its slot, so the next pose evicted it"
    );
}
