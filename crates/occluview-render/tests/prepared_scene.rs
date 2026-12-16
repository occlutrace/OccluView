//! Prepared-scene tests.

#![allow(
    clippy::expect_used,
    reason = "prepared-scene tests assert update outcomes and setup"
)]

mod common;

use occluview_core::Mesh;
use occluview_core::test_support::render_triangle_mesh;
use occluview_render::{
    Offscreen, PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate, SculptFaceUpdate,
    SculptTopologyDelta, SculptVertexUpdate, ViewportSpec,
};

use common::{
    camera_at, gpu_test_lock, identity_uniform, point_cloud_mesh, studio_source,
    test_render_deadline,
};

#[test]
fn prepared_scene_rejects_same_length_different_mesh_topology() {
    let _gpu = gpu_test_lock();
    let original = render_triangle_mesh().expect("valid triangle mesh");
    // A freshly built mesh mints a new topology id even when its counts match, so
    // the update must rebuild instead of matching on counts.
    let replacement = render_triangle_mesh().expect("valid triangle mesh");
    assert_eq!(original.vertices().len(), replacement.vertices().len());
    assert_eq!(original.indices().len(), replacement.indices().len());

    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mut prepared = offscreen.prepare_scene(&[studio_source(&original)]);

    let updated = prepared.update(
        offscreen.renderer(),
        &[PreparedSceneUpdate {
            topology: PreparedSceneTopology::from_mesh(&replacement),
            uniform: identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0),
            visible: true,
            wireframe: false,
            contact: None,
        }],
    );

    assert!(
        !updated,
        "same layer count is not enough: changed mesh topology must rebuild GPU buffers"
    );
}

#[test]
fn rejected_topology_update_leaves_every_entry_unchanged() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let other = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_at(2.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mut prepared = offscreen.prepare_scene(&[studio_source(&mesh), studio_source(&mesh)]);
    let spec = ViewportSpec {
        size_px: [96, 64],
        background: [0.78, 0.80, 0.82, 1.0],
    };
    let before = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &prepared,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render before rejected update");

    let updated = prepared.update(
        offscreen.renderer(),
        &[
            PreparedSceneUpdate {
                topology: PreparedSceneTopology::from_mesh(&mesh),
                uniform: identity_uniform([1.0, 0.0, 0.0, 1.0], 1.0),
                visible: false,
                wireframe: false,
                contact: None,
            },
            PreparedSceneUpdate {
                topology: PreparedSceneTopology::from_mesh(&other),
                uniform: identity_uniform([0.0, 1.0, 0.0, 1.0], 1.0),
                visible: false,
                wireframe: false,
                contact: None,
            },
        ],
    );
    assert!(
        !updated,
        "a differing second topology must reject the whole update"
    );
    let after = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &prepared,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render after rejected update");

    assert_eq!(before, after, "a rejected update must not write any entry");
}

#[test]
fn prepared_scene_update_rejects_a_different_layer_count() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mut prepared = offscreen.prepare_scene(&[studio_source(&mesh), studio_source(&mesh)]);
    let update = PreparedSceneUpdate {
        topology: PreparedSceneTopology::from_mesh(&mesh),
        uniform: identity_uniform([1.0, 0.0, 0.0, 1.0], 1.0),
        visible: false,
        wireframe: false,
        contact: None,
    };
    assert!(
        !prepared.update(offscreen.renderer(), &[]),
        "an update with no layers must be rejected"
    );
    assert!(
        !prepared.update(offscreen.renderer(), &[update]),
        "an update with fewer layers than the prepared scene must be rejected"
    );
}

#[test]
fn prepared_scene_rejects_invalid_sparse_vertex_ids() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    let vertices = mesh.vertices().to_vec();

    assert!(
        !prepared.write_entry_vertices_sparse(
            offscreen.renderer(),
            &topology,
            &vertices,
            &[vertices.len()],
        ),
        "a sparse upload must fail closed when any touched id is outside the vertex array"
    );
    assert!(
        !prepared.write_entry_vertices_sparse(offscreen.renderer(), &topology, &vertices, &[2, 0]),
        "a sparse upload must reject unsorted ids instead of relying on a debug-only assertion"
    );
}

#[test]
fn prepared_scene_rejects_vertex_count_changes_before_uploading() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    for count in [2, 4] {
        let vertices = vec![mesh.vertices()[0]; count];
        assert!(!prepared.write_entry_vertices(offscreen.renderer(), &topology, &vertices));
        assert!(!prepared.write_entry_vertices_sparse(
            offscreen.renderer(),
            &topology,
            &vertices,
            &[0],
        ));
    }
    assert!(prepared.write_entry_vertices(offscreen.renderer(), &topology, mesh.vertices()));
    assert!(prepared.write_entry_vertices_sparse(
        offscreen.renderer(),
        &topology,
        mesh.vertices(),
        &[0],
    ));
    assert!(!offscreen.renderer().is_gpu_faulted());
}

#[test]
fn a_point_cloud_wireframe_flag_does_not_force_a_scene_rebuild() {
    let _gpu = gpu_test_lock();
    let mesh = point_cloud_mesh();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0);
    let mut prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform,
        visible: true,
        wireframe: true,
        contact: None,
    }]);

    assert!(
        prepared.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology: PreparedSceneTopology::from_mesh(&mesh),
                uniform,
                visible: true,
                wireframe: true,
                contact: None,
            }],
        ),
        "a point cloud wireframe flag must not force a scene rebuild"
    );
}

#[test]
fn an_empty_triangle_mesh_wireframe_flag_does_not_force_a_scene_rebuild() {
    let _gpu = gpu_test_lock();
    let mesh = Mesh::empty();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0);
    let mut prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform,
        visible: true,
        wireframe: true,
        contact: None,
    }]);

    assert!(
        prepared.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology: PreparedSceneTopology::from_mesh(&mesh),
                uniform,
                visible: true,
                wireframe: true,
                contact: None,
            }],
        ),
        "an empty triangle mesh wireframe flag must not force a scene rebuild"
    );
}

#[test]
fn an_empty_wireframe_scene_accepts_sculpt_geometry() {
    let _gpu = gpu_test_lock();
    let empty = Mesh::empty();
    let replacement = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0);
    let mut prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &empty,
        uniform,
        visible: true,
        wireframe: true,
        contact: None,
    }]);
    let topology = PreparedSceneTopology::from_mesh(&empty);

    assert!(
        prepared
            .write_entry_sculpt_geometry(
                offscreen.renderer(),
                &topology,
                replacement.vertices(),
                replacement.indices(),
            )
            .is_some(),
        "the stored wireframe buffer must allow the first sculpt geometry upload"
    );
}

#[test]
fn prepared_scene_refuses_wireframe_without_stored_wireframe_indices() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0);
    let mut prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }]);

    let updated = prepared.update(
        offscreen.renderer(),
        &[PreparedSceneUpdate {
            topology: PreparedSceneTopology::from_mesh(&mesh),
            uniform,
            visible: true,
            wireframe: true,
            contact: None,
        }],
    );

    assert!(
        !updated,
        "enabling wireframe on an entry prepared without line indices must rebuild the scene"
    );
}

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

#[test]
fn visible_sculpt_target_requires_a_visible_matching_triangle_mesh() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cloud = point_cloud_mesh();
    let other = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0);
    let prepared = offscreen.prepare_scene(&[
        studio_source(&mesh),
        PreparedSceneSource {
            mesh: &cloud,
            uniform,
            visible: true,
            wireframe: false,
            contact: None,
        },
        PreparedSceneSource {
            mesh: &mesh,
            uniform,
            visible: false,
            wireframe: false,
            contact: None,
        },
    ]);
    let mesh_topology = PreparedSceneTopology::from_mesh(&mesh);
    assert!(prepared.has_visible_sculpt_target(0, &mesh_topology));
    assert!(!prepared.has_visible_sculpt_target(1, &PreparedSceneTopology::from_mesh(&cloud)));
    assert!(!prepared.has_visible_sculpt_target(2, &mesh_topology));
    assert!(!prepared.has_visible_sculpt_target(3, &mesh_topology));
    assert!(!prepared.has_visible_sculpt_target(0, &PreparedSceneTopology::from_mesh(&other)));
}
