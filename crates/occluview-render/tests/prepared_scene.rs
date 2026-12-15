//! Prepared-scene tests.

#![allow(clippy::expect_used)]

mod common;

use glam::Vec3;
use occluview_core::test_support::render_triangle_mesh;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{
    GpuCamera, GpuMeshUniform, Offscreen, PreparedScene, PreparedSceneSource,
    PreparedSceneTopology, PreparedSceneUpdate, PreparedViewportRequest, SculptFaceUpdate,
    SculptTopologyDelta, ViewportSpec,
};

use common::{
    camera_at, camera_looking_at_origin, count_lit_pixels, gpu_test_lock, identity_uniform,
    pixel_at, pixel_luma, point_cloud_mesh, test_render_deadline, SIZE,
};

fn opposite_normal_triangles() -> Mesh {
    let mut builder = MeshBuilder::new();
    let front_left =
        builder.push_vertex(Vertex::at(Vec3::new(-0.75, -0.45, 0.0)).with_normal(Vec3::Z));
    let front_right =
        builder.push_vertex(Vertex::at(Vec3::new(-0.15, -0.45, 0.0)).with_normal(Vec3::Z));
    let front_top =
        builder.push_vertex(Vertex::at(Vec3::new(-0.45, 0.45, 0.0)).with_normal(Vec3::Z));
    builder.push_triangle(front_left, front_right, front_top);

    let back_left =
        builder.push_vertex(Vertex::at(Vec3::new(0.15, -0.45, 0.0)).with_normal(-Vec3::Z));
    let back_right =
        builder.push_vertex(Vertex::at(Vec3::new(0.75, -0.45, 0.0)).with_normal(-Vec3::Z));
    let back_top =
        builder.push_vertex(Vertex::at(Vec3::new(0.45, 0.45, 0.0)).with_normal(-Vec3::Z));
    builder.push_triangle(back_left, back_right, back_top);
    builder.build().expect("valid opposite-normal mesh")
}

fn reversed_winding_triangle() -> Mesh {
    let mut builder = MeshBuilder::new();
    let a = builder.push_vertex(Vertex::at(Vec3::new(-0.5, -0.45, 0.0)).with_normal(Vec3::Z));
    let b = builder.push_vertex(Vertex::at(Vec3::new(0.0, 0.45, 0.0)).with_normal(Vec3::Z));
    let c = builder.push_vertex(Vertex::at(Vec3::new(0.5, -0.45, 0.0)).with_normal(Vec3::Z));
    builder.push_triangle(a, b, c);
    builder.build().expect("valid reversed-winding mesh")
}

fn render_lighting_view(
    offscreen: &Offscreen,
    prepared: &PreparedScene,
    camera: &GpuCamera,
) -> Vec<u8> {
    pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        prepared,
        camera,
        ViewportSpec {
            size_px: [96, 64],
            background: [0.039, 0.039, 0.039, 1.0],
        },
        test_render_deadline(),
    ))
    .expect("render orbit lighting view")
}

fn pixel_delta_sum(left: &[u8], right: &[u8]) -> u64 {
    left.iter()
        .zip(right)
        .map(|(lhs, rhs)| u64::from(lhs.abs_diff(*rhs)))
        .sum()
}

/// Source for `mesh` with the studio tint used by most prepared-scene tests.
fn studio_source(mesh: &Mesh) -> PreparedSceneSource<'_> {
    PreparedSceneSource {
        mesh,
        uniform: identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0),
        visible: true,
        wireframe: false,
        contact: None,
    }
}

#[test]
fn prepared_scene_camera_projection_matches_its_viewport_shape() {
    let camera = camera_at(2.0);
    let expected = 1.0 / ((45.0_f32.to_radians() / 2.0).tan() * (96.0 / 64.0));
    assert!(
        (camera.projection[0] - expected).abs() < 1.0e-5,
        "projection x scale {} does not match the 96x64 viewport ({expected})",
        camera.projection[0]
    );
}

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
    let mut prepared = offscreen.prepare_scene(&[
        studio_source(&mesh),
        studio_source(&mesh),
    ]);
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

    assert_eq!(
        before, after,
        "a rejected update must not write any entry"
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
fn prepared_viewport_can_draw_selection_overlay_after_base_scene() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let overlay = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_at(2.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let base = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let overlay_scene = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &overlay,
        uniform: GpuMeshUniform {
            tint: [1.0, 0.58, 0.06, 1.0],
            opacity: 0.45,
            ..identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0)
        },
        visible: true,
        wireframe: true,
        contact: None,
    }]);
    let spec = ViewportSpec {
        size_px: [96, 64],
        background: [0.78, 0.80, 0.82, 1.0],
    };

    let base_pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &base,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render base scene");
    let overlay_pixels = pollster::block_on(
        offscreen.render_prepared_viewport_with_overlay_with_deadline(PreparedViewportRequest {
            scene: &base,
            overlay: Some(&overlay_scene),
            camera: &cam,
            spec,
            deadline: test_render_deadline(),
        }),
    )
    .expect("render scene with overlay");

    assert!(
        pixel_delta_sum(&base_pixels, &overlay_pixels) > 1_000,
        "selection overlay should visibly affect the rendered viewport"
    );
}

#[test]
fn studio_material_lights_opposite_normals_evenly() {
    let _gpu = gpu_test_lock();
    let mesh = opposite_normal_triangles();
    let cam = camera_at(2.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &prepared,
        &cam,
        ViewportSpec {
            size_px: [96, 64],
            background: [0.78, 0.80, 0.82, 1.0],
        },
        test_render_deadline(),
    ))
    .expect("render opposite normals");

    let front = pixel_at(&pixels, 96, 29, 36);
    let back = pixel_at(&pixels, 96, 66, 36);
    // The shader flips each normal toward the viewer, so both surfaces light evenly.
    assert!(
        pixel_luma(front) > 520 && pixel_luma(back) > 520,
        "opposite-normal triangles must both stay brightly, evenly lit: front={front:?} back={back:?}"
    );
    assert!(
        (pixel_luma(front) - pixel_luma(back)).abs() < 24,
        "opposite normals must light evenly with no half-shadow tint: front={front:?} back={back:?}"
    );
}

#[test]
fn studio_material_keeps_both_sides_readable_while_orbiting() {
    let _gpu = gpu_test_lock();
    let mesh = opposite_normal_triangles();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);

    for (view, pixels) in [
        (
            "positive z",
            render_lighting_view(&offscreen, &prepared, &camera_at(2.0)),
        ),
        (
            "negative z",
            render_lighting_view(&offscreen, &prepared, &camera_at(-2.0)),
        ),
    ] {
        for (x, side) in [(29, "left"), (66, "right")] {
            let pixel = pixel_at(&pixels, 96, x, 36);
            assert!(
                pixel_luma(pixel) > 200,
                "{side} surface must stay readable from {view}: pixel={pixel:?}"
            );
        }
    }
}

#[test]
fn studio_material_draws_reversed_winding_meshes() {
    let _gpu = gpu_test_lock();
    let mesh = reversed_winding_triangle();
    let cam = camera_at(2.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &prepared,
        &cam,
        ViewportSpec {
            size_px: [96, 64],
            background: [0.78, 0.80, 0.82, 1.0],
        },
        test_render_deadline(),
    ))
    .expect("render reversed winding");

    let center = pixel_at(&pixels, 96, 48, 36);
    assert!(
        pixel_luma(center) > 450 && center[2] > center[0],
        "reversed-winding mesh should remain visible with a cool inspection tint, center={center:?}"
    );
}

#[test]
fn prepared_scene_point_cloud_uses_readable_splats() {
    let _gpu = gpu_test_lock();
    let mesh = point_cloud_mesh();
    let cam = camera_at(2.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[studio_source(&mesh)]);
    let pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &prepared,
        &cam,
        ViewportSpec {
            size_px: [96, 64],
            background: [0.039, 0.039, 0.039, 1.0],
        },
        test_render_deadline(),
    ))
    .expect("render prepared point cloud");

    let non_bg = count_lit_pixels(&pixels);
    assert!(
        non_bg > 80,
        "prepared point cloud stayed sparse ({non_bg} non-bg pixels); expected readable splats"
    );
    assert!(
        non_bg < 500,
        "prepared point cloud splats grew too large ({non_bg} non-bg pixels)"
    );
}

#[test]
fn prepared_viewport_renders_rectangular_extent() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let uniform = identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0);
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }]);
    let spec = ViewportSpec {
        size_px: [96, 48],
        background: [0.78, 0.80, 0.82, 1.0],
    };

    let pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &prepared,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render prepared viewport");

    assert_eq!(pixels.len(), 96 * 48 * 4);
    let background = [pixels[0], pixels[1], pixels[2]];
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| [pixel[0], pixel[1], pixel[2]] != background),
        "a prepared viewport must draw the mesh, not only clear the background"
    );
}

#[test]
fn prepared_scene_opacity_blends_with_background() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let spec = ViewportSpec {
        size_px: [SIZE, SIZE],
        background: [0.0, 0.0, 0.0, 1.0],
    };

    let opaque_uniform = identity_uniform([1.0, 0.0, 0.0, 1.0], 1.0);
    let opaque = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform: opaque_uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }]);
    let opaque_pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &opaque,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render opaque");

    let transparent_uniform = identity_uniform([1.0, 0.0, 0.0, 1.0], 0.5);
    let transparent = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform: transparent_uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }]);
    let transparent_pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &transparent,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render transparent");

    let opaque_center = pixel_at(&opaque_pixels, usize::from(SIZE), 32, 32);
    let transparent_center = pixel_at(&transparent_pixels, usize::from(SIZE), 32, 32);

    assert!(
        transparent_center[0] > 16,
        "transparent triangle did not render: {transparent_center:?}"
    );
    assert!(
        transparent_center[0] < opaque_center[0],
        "opacity did not reduce red channel: transparent={transparent_center:?} opaque={opaque_center:?}"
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
