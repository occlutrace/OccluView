//! Sculpt delta and wireframe interaction tests for prepared scenes.

use super::*;
use occluview_render::{SculptFaceUpdate, SculptTopologyDelta, SculptVertexUpdate};

#[test]
fn sculpt_delta_validation_rejects_inconsistent_updates() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mut prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    let renderer = offscreen.renderer();
    let valid = SculptTopologyDelta {
        base_vertex_count: mesh.vertices().len(),
        appended_vertices: Vec::new(),
        updated_vertices: Vec::new(),
        base_index_count: mesh.indices().len(),
        live_index_count: mesh.indices().len(),
        face_updates: vec![SculptFaceUpdate {
            triangle: 0,
            indices: [0, 1, 2],
        }],
        dirty_triangles: Vec::new(),
    };
    let mut stale_base = valid.clone();
    stale_base.base_vertex_count += 1;
    let mut ragged_live_indices = valid.clone();
    ragged_live_indices.live_index_count += 1;
    let mut missing_new_triangle = valid.clone();
    missing_new_triangle.live_index_count += 3;
    let mut unsorted_faces = valid.clone();
    unsorted_faces.live_index_count += 3;
    unsorted_faces.face_updates = vec![
        SculptFaceUpdate {
            triangle: 1,
            indices: [0, 1, 2],
        },
        SculptFaceUpdate {
            triangle: 0,
            indices: [0, 1, 2],
        },
    ];
    let mut out_of_range_face = valid.clone();
    out_of_range_face.face_updates[0].indices[0] =
        u32::try_from(mesh.vertices().len()).expect("vertex count fits u32");
    for invalid in [
        stale_base,
        ragged_live_indices,
        missing_new_triangle,
        unsorted_faces,
        out_of_range_face,
    ] {
        assert!(
            prepared
                .write_entry_sculpt_delta(renderer, &topology, &invalid)
                .is_none()
        );
    }
    assert!(
        prepared
            .write_entry_sculpt_delta(renderer, &topology, &valid)
            .is_some()
    );
}

#[test]
fn sculpt_delta_validation_rejects_invalid_vertex_updates_and_face_slots() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mut prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    let renderer = offscreen.renderer();
    let valid = SculptTopologyDelta {
        base_vertex_count: mesh.vertices().len(),
        appended_vertices: Vec::new(),
        updated_vertices: Vec::new(),
        base_index_count: mesh.indices().len(),
        live_index_count: mesh.indices().len(),
        face_updates: vec![SculptFaceUpdate {
            triangle: 0,
            indices: [mesh.indices()[0], mesh.indices()[1], mesh.indices()[2]],
        }],
        dirty_triangles: Vec::new(),
    };
    let mut out_of_range_vertex = valid.clone();
    out_of_range_vertex.updated_vertices = vec![SculptVertexUpdate {
        vertex: u32::try_from(mesh.vertices().len()).expect("vertex count fits u32"),
        value: mesh.vertices()[0],
    }];
    let mut unsorted_vertices = valid.clone();
    unsorted_vertices.updated_vertices = vec![
        SculptVertexUpdate {
            vertex: 2,
            value: mesh.vertices()[0],
        },
        SculptVertexUpdate {
            vertex: 0,
            value: mesh.vertices()[0],
        },
    ];
    let mut out_of_range_face_slot = valid.clone();
    out_of_range_face_slot.face_updates[0].triangle =
        u32::try_from(mesh.indices().len() / 3).expect("triangle count fits u32");
    for invalid in [
        out_of_range_vertex,
        unsorted_vertices,
        out_of_range_face_slot,
    ] {
        assert!(
            prepared
                .write_entry_sculpt_delta(renderer, &topology, &invalid)
                .is_none()
        );
    }
    assert!(
        prepared
            .write_entry_sculpt_delta(renderer, &topology, &valid)
            .is_some()
    );
}

#[test]
fn a_delta_does_not_restore_wireframe_after_a_non_wireframe_geometry_rebuild() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0);
    let mut prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform,
        visible: true,
        wireframe: true,
        contact: None,
    }]);
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    assert!(
        prepared.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology,
                uniform,
                visible: true,
                wireframe: false,
                contact: None,
            }],
        ),
        "disabling wireframe must succeed"
    );
    assert!(
        prepared
            .write_entry_sculpt_geometry(
                offscreen.renderer(),
                &topology,
                mesh.vertices(),
                mesh.indices(),
            )
            .is_some(),
        "geometry write without wireframe must succeed"
    );
    let delta = SculptTopologyDelta {
        base_vertex_count: mesh.vertices().len(),
        appended_vertices: Vec::new(),
        updated_vertices: Vec::new(),
        base_index_count: mesh.indices().len(),
        live_index_count: mesh.indices().len(),
        face_updates: vec![SculptFaceUpdate {
            triangle: 0,
            indices: [mesh.indices()[0], mesh.indices()[1], mesh.indices()[2]],
        }],
        dirty_triangles: Vec::new(),
    };
    assert!(
        prepared
            .write_entry_sculpt_delta(offscreen.renderer(), &topology, &delta)
            .is_some(),
        "the delta must apply to the rebuilt entry"
    );
    assert!(
        !prepared.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology,
                uniform,
                visible: true,
                wireframe: true,
                contact: None,
            }],
        ),
        "a delta after a geometry write without wireframe must leave the entry without valid wireframe indices"
    );
}

#[test]
fn a_delta_after_a_non_wireframe_geometry_write_skips_wireframe_bytes() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0);
    let mut prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform,
        visible: true,
        wireframe: true,
        contact: None,
    }]);
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    assert!(
        prepared.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology,
                uniform,
                visible: true,
                wireframe: false,
                contact: None,
            }],
        ),
        "disabling wireframe must succeed"
    );
    assert!(
        prepared
            .write_entry_sculpt_geometry(
                offscreen.renderer(),
                &topology,
                mesh.vertices(),
                mesh.indices(),
            )
            .is_some(),
        "geometry write without wireframe must succeed"
    );
    let delta = SculptTopologyDelta {
        base_vertex_count: mesh.vertices().len(),
        appended_vertices: Vec::new(),
        updated_vertices: Vec::new(),
        base_index_count: mesh.indices().len(),
        live_index_count: mesh.indices().len(),
        face_updates: vec![SculptFaceUpdate {
            triangle: 0,
            indices: [mesh.indices()[0], mesh.indices()[1], mesh.indices()[2]],
        }],
        dirty_triangles: Vec::new(),
    };
    let stats = prepared
        .write_entry_sculpt_delta(offscreen.renderer(), &topology, &delta)
        .expect("the delta must apply to the rebuilt entry");
    assert_eq!(stats.bytes_written, 12);
}

/// Committing a stroke mints a new topology id for geometry the buffers already hold.
#[test]
fn a_committed_stroke_keeps_its_buffers_and_refuses_another_shape() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mut prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    let committed = mesh
        .with_sculpted_geometry(mesh.vertices().to_vec(), mesh.indices().to_vec())
        .expect("same shape");
    let update = PreparedSceneUpdate {
        topology: PreparedSceneTopology::from_mesh(&committed),
        uniform: identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0),
        visible: true,
        wireframe: false,
        contact: None,
    };
    assert!(!prepared.update(offscreen.renderer(), std::slice::from_ref(&update)));

    let mut longer = mesh.indices().to_vec();
    longer.extend_from_slice(&mesh.indices()[..3]);
    let other = mesh
        .with_sculpted_geometry(mesh.vertices().to_vec(), longer)
        .expect("valid mesh");
    assert!(!prepared.adopt_sculpted_mesh(&topology, &other));

    assert!(prepared.adopt_sculpted_mesh(&topology, &committed));
    assert!(
        prepared.update(offscreen.renderer(), &[update]),
        "the adopted entry needs no upload"
    );
}
