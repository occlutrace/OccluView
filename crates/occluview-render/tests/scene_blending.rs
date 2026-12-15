//! Scene draw-list alpha-blending and entry-order tests.

#![allow(
    clippy::expect_used,
    reason = "scene-blending tests assert layer order and pixel output"
)]

mod common;

use glam::Vec3;

use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{Offscreen, SceneDrawEntry};

use common::{
    camera_looking_at_origin, colored_dome_mesh, dark_thumbnail_spec, gpu_test_lock,
    identity_uniform, test_render_deadline, SIZE,
};

fn full_frame_quad_mesh(color: [u8; 4]) -> Mesh {
    let mut builder = MeshBuilder::new();
    let corners = [
        Vec3::new(-2.0, -2.0, 0.0),
        Vec3::new(2.0, -2.0, 0.0),
        Vec3::new(2.0, 2.0, 0.0),
        Vec3::new(-2.0, 2.0, 0.0),
    ]
    .map(|position| {
        builder.push_vertex(Vertex::at(position).with_normal(Vec3::Z).with_color(color))
    });
    builder.push_triangle(corners[0], corners[1], corners[2]);
    builder.push_triangle(corners[0], corners[2], corners[3]);
    builder.build().expect("valid quad mesh")
}

#[test]
fn render_scene_with_deadline_blends_a_translucent_entry() {
    let _gpu = gpu_test_lock();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mesh = colored_dome_mesh([255, 0, 0, 255]);
    let render = |opacity: f32| {
        let uniform = identity_uniform([1.0, 0.0, 0.0, 1.0], opacity);
        let entries = [SceneDrawEntry {
            mesh: &mesh,
            uniform: &uniform,
            texture: None,
        }];
        pollster::block_on(offscreen.render_scene_with_deadline(
            &entries,
            &cam,
            dark_thumbnail_spec(),
            test_render_deadline(),
        ))
        .expect("render scene")
    };
    let opaque = render(1.0);
    let translucent = render(0.5);
    let center = (usize::from(SIZE / 2) * usize::from(SIZE) + usize::from(SIZE / 2)) * 4;
    let opaque_center = &opaque[center..center + 4];
    let translucent_center = &translucent[center..center + 4];
    assert!(
        translucent_center[0] < opaque_center[0],
        "a half-opacity red entry rendered as {} against the opaque {}",
        translucent_center[0],
        opaque_center[0]
    );
    assert_eq!(
        translucent_center[3],
        u8::MAX,
        "blending over an opaque background must leave alpha opaque"
    );
}

#[test]
fn blended_entry_listed_first_composites_over_an_opaque_entry() {
    let _gpu = gpu_test_lock();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let opaque_mesh = full_frame_quad_mesh([0, 255, 0, 255]);
    let blended_mesh = full_frame_quad_mesh([255, 0, 0, 255]);
    let opaque_uniform = identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0);
    let mut blended_uniform = identity_uniform([1.0, 1.0, 1.0, 1.0], 0.5);
    // Column-major model matrix: lift the blended quad 0.2 toward the camera.
    blended_uniform.model[14] = 0.2;
    let render = |entries: &[SceneDrawEntry<'_>]| {
        pollster::block_on(offscreen.render_scene_with_deadline(
            entries,
            &cam,
            dark_thumbnail_spec(),
            test_render_deadline(),
        ))
        .expect("render scene")
    };
    let opaque_only = render(&[SceneDrawEntry {
        mesh: &opaque_mesh,
        uniform: &opaque_uniform,
        texture: None,
    }]);
    let combined = render(&[
        SceneDrawEntry {
            mesh: &blended_mesh,
            uniform: &blended_uniform,
            texture: None,
        },
        SceneDrawEntry {
            mesh: &opaque_mesh,
            uniform: &opaque_uniform,
            texture: None,
        },
    ]);
    let center = (usize::from(SIZE / 2) * usize::from(SIZE) + usize::from(SIZE / 2)) * 4;
    let opaque_red = i32::from(opaque_only[center]);
    let combined_red = i32::from(combined[center]);
    assert!(
        combined_red - opaque_red >= 40,
        "the blended entry listed first added {} over the opaque {} red channel",
        combined_red - opaque_red,
        opaque_red
    );
}
