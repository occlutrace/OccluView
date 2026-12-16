//! Thumbnail camera framing, projection, tint, and loader tests.

#![allow(
    clippy::float_cmp,
    reason = "framing tests compare exact camera fixture values"
)]

use glam::{Vec3, Vec4};
use occluview_core::{
    Aabb, Camera, DEFAULT_UNTEXTURED_MESH_TINT, Mesh, MeshBuilder, MeshTexture, Vertex,
};
use occluview_render::camera_view_matrix;

use super::*;

fn assert_tint_eq(actual: [f32; 4], expected: [f32; 4]) {
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(left, right)| left.to_bits() == right.to_bits()),
        "actual={actual:?} expected={expected:?}"
    );
}

#[test]
fn thumbnail_camera_keeps_occlusal_orientation_but_frames_projected_bounds_tightly() {
    let mesh = Mesh::new(
        Some("fixture".into()),
        vec![
            Vertex::at(Vec3::new(-12.0, -2.0, -8.0)),
            Vertex::at(Vec3::new(16.0, 3.0, 10.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    );
    let mesh = mesh.expect("the fixture mesh must build");
    let app_camera = Camera::default().frame_occlusal(mesh.bbox(), 45.0_f32.to_radians());
    let thumbnail_camera = rendering::thumbnail_camera_for_bbox(mesh.bbox());

    assert_eq!(thumbnail_camera.target, app_camera.target);
    assert_eq!(thumbnail_camera.yaw.to_bits(), app_camera.yaw.to_bits());
    assert_eq!(thumbnail_camera.pitch.to_bits(), app_camera.pitch.to_bits());
    assert_eq!(thumbnail_camera.projection, app_camera.projection);
    assert!(thumbnail_camera.orthographic_height < app_camera.orthographic_height);

    let view_projection = rendering::thumbnail_projection_matrix(&thumbnail_camera)
        * camera_view_matrix(&thumbnail_camera);
    let bbox = mesh.bbox();
    let mut max_ndc_axis = 0.0_f32;
    for x in [bbox.min.x, bbox.max.x] {
        for y in [bbox.min.y, bbox.max.y] {
            for z in [bbox.min.z, bbox.max.z] {
                let clip = view_projection * Vec4::new(x, y, z, 1.0);
                let ndc = clip.truncate() / clip.w;
                max_ndc_axis = max_ndc_axis.max(ndc.x.abs()).max(ndc.y.abs());
            }
        }
    }
    assert!(
        max_ndc_axis <= 1.0,
        "the projected bbox leaves the frame: max half-extent {max_ndc_axis}"
    );
    assert!(
        (max_ndc_axis - 0.86).abs() < 1e-4,
        "the projected bbox fills {max_ndc_axis} of the half-frame, expected 0.86"
    );
}

#[test]
fn thumbnail_mesh_frame_ignores_sparse_outliers() {
    let mesh = fixtures::point_cluster_with_outlier();
    let mesh = mesh.expect("the fixture mesh must build");
    let camera = rendering::thumbnail_camera_for_mesh(&mesh);
    let bbox_camera = rendering::thumbnail_camera_for_bbox(mesh.bbox());
    assert!(camera.orthographic_height < bbox_camera.orthographic_height * 0.35);
}

#[test]
fn planar_mesh_edge_on_to_occlusal_falls_back_to_a_side_preset() {
    let mesh = Mesh::new(
        Some("edge-on".into()),
        vec![
            Vertex::at(Vec3::new(0.0, -5.0, -5.0)),
            Vertex::at(Vec3::new(0.0, 5.0, -5.0)),
            Vertex::at(Vec3::new(0.0, 5.0, 5.0)),
            Vertex::at(Vec3::new(0.0, -5.0, 5.0)),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .expect("the edge-on fixture mesh must build");
    let occlusal = rendering::thumbnail_camera_for_bbox(mesh.bbox());
    let camera = rendering::thumbnail_camera_for_mesh(&mesh);

    assert_ne!(
        camera.yaw.to_bits(),
        occlusal.yaw.to_bits(),
        "a mesh seen edge-on by the occlusal preset must switch to a side preset"
    );
}

#[test]
fn thumbnail_projection_uses_orthographic_when_camera_is_orthographic() {
    let camera = Camera::default().frame_occlusal(
        Aabb::from_min_max(Vec3::new(-10.0, -2.0, -8.0), Vec3::new(10.0, 2.0, 8.0)),
        45.0_f32.to_radians(),
    );
    let actual = rendering::thumbnail_projection_matrix(&camera);
    let half_height = camera.orthographic_height * 0.5;
    let expected = glam::camera::rh::proj::directx::orthographic(
        -half_height,
        half_height,
        -half_height,
        half_height,
        camera.near,
        camera.far,
    );
    assert_eq!(actual, expected);
}

#[test]
fn thumbnail_uniform_uses_stone_tint_for_untextured_mesh() {
    let mesh = Mesh::empty();
    let uniform = rendering::thumbnail_mesh_uniform(&mesh);
    assert_tint_eq(uniform.tint, DEFAULT_UNTEXTURED_MESH_TINT);
    assert_eq!(uniform.has_texture, 0);
}

#[test]
fn thumbnail_uniform_keeps_textured_mesh_colors_neutral() {
    let mut mesh = Mesh::empty();
    mesh.set_texture(MeshTexture::white_1x1());
    let uniform = rendering::thumbnail_mesh_uniform(&mesh);
    assert_tint_eq(uniform.tint, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(uniform.has_texture, 1);
}

#[test]
fn thumbnail_uniform_keeps_vertex_colored_mesh_colors_neutral() {
    let mut builder = MeshBuilder::new();
    let a = builder.push_vertex(Vertex::at(Vec3::ZERO).with_color([255, 64, 32, 255]));
    let b = builder.push_vertex(Vertex::at(Vec3::X).with_color([255, 64, 32, 255]));
    let c = builder.push_vertex(Vertex::at(Vec3::Y).with_color([255, 64, 32, 255]));
    builder.push_triangle(a, b, c);
    let mesh = builder.build().expect("a vertex-colored triangle");
    assert!(mesh.has_vertex_colors(), "fixture must carry vertex colors");

    let uniform = rendering::thumbnail_mesh_uniform(&mesh);
    assert_tint_eq(uniform.tint, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(uniform.has_texture, 0);
}

#[test]
fn thumbnail_uniform_ignores_an_unusable_texture() {
    let mut mesh = Mesh::empty();
    for texture in [
        MeshTexture::new(0, 0, Vec::new()),
        MeshTexture {
            width: 2,
            height: 2,
            rgba: vec![1, 2, 3, 4],
        },
    ] {
        mesh.set_texture(texture);
        let uniform = rendering::thumbnail_mesh_uniform(&mesh);
        assert_eq!(uniform.has_texture, 0);
        assert_tint_eq(uniform.tint, DEFAULT_UNTEXTURED_MESH_TINT);
    }
}

/// Facet normals are axis aligned; a welded average would not be.
#[test]
fn the_thumbnail_loader_keeps_the_normals_the_file_wrote() {
    let mut bytes = fixtures::dense_binary_stl_strip(120);
    for triangle in 0..120_usize {
        let normal: [f32; 3] = if triangle % 2 == 0 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let record_start = 84 + triangle * 50;
        for (component, value) in normal.iter().enumerate() {
            let offset = record_start + component * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    let mesh = load_thumbnail_mesh_from_bytes(Some("stl"), &bytes).expect("a strip is a mesh");

    for (triangle, vertices) in mesh.vertices().as_chunks::<3>().0.iter().enumerate() {
        let expected = if triangle % 2 == 0 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        for vertex in vertices {
            assert_eq!(
                vertex.normal, expected,
                "triangle {triangle} normal changed during load"
            );
        }
    }
    assert!(
        mesh.principal_frame_cached().is_none(),
        "nothing that draws a thumbnail asks for a principal frame"
    );
}
