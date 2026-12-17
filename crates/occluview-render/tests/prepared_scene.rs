//! Prepared-scene tests.

#![allow(
    clippy::expect_used,
    reason = "prepared-scene tests assert update outcomes and setup"
)]

mod common;
#[path = "prepared_scene/sculpt_delta.rs"]
mod sculpt_delta;

use occluview_core::Mesh;
use occluview_core::test_support::render_triangle_mesh;
use occluview_render::{
    Offscreen, PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate, ViewportSpec,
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
