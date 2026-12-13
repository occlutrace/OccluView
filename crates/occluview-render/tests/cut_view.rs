//! Cut-view tests for the offscreen renderer.

#![allow(clippy::expect_used)]

mod common;

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, test_render_deadline,
};
use glam::Vec3;
use occluview_core::test_support::render_triangle_mesh;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{ClipPlane, ClippedMeshRequest, CutMeshRequest, GpuCamera, Offscreen};

fn closed_cube_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let mut push_quad = |positions: [[f32; 3]; 4], normal: Vec3| {
        let indices = positions.map(|position| {
            b.push_vertex(Vertex::at(Vec3::from_array(position)).with_normal(normal))
        });
        b.push_triangle(indices[0], indices[1], indices[2]);
        b.push_triangle(indices[0], indices[2], indices[3]);
    };
    let lo = -0.5;
    let hi = 0.5;
    push_quad(
        [[lo, lo, hi], [hi, lo, hi], [hi, hi, hi], [lo, hi, hi]],
        Vec3::Z,
    );
    push_quad(
        [[lo, lo, lo], [lo, hi, lo], [hi, hi, lo], [hi, lo, lo]],
        -Vec3::Z,
    );
    push_quad(
        [[hi, lo, lo], [hi, hi, lo], [hi, hi, hi], [hi, lo, hi]],
        Vec3::X,
    );
    push_quad(
        [[lo, lo, lo], [lo, lo, hi], [lo, hi, hi], [lo, hi, lo]],
        -Vec3::X,
    );
    push_quad(
        [[lo, hi, lo], [lo, hi, hi], [hi, hi, hi], [hi, hi, lo]],
        Vec3::Y,
    );
    push_quad(
        [[lo, lo, lo], [hi, lo, lo], [hi, lo, hi], [lo, lo, hi]],
        -Vec3::Y,
    );
    b.build().expect("valid closed cube mesh")
}

fn camera_looking_from_negative_z() -> GpuCamera {
    let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, -2.0), Vec3::ZERO, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(45.0_f32.to_radians(), 1.0, 0.1, 100.0);
    GpuCamera::new(
        view,
        proj,
        Vec3::new(0.0, 0.0, -1.0),
        Vec3::new(0.0, 0.0, -2.0),
    )
}

/// Clips a triangle with plane normal `+Y` at distance 0 and checks that
/// roughly half the visible pixels disappear.
#[test]
fn cut_triangle_discard_removes_pixels() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");

    let spec = dark_thumbnail_spec();
    let full_pixels = pollster::block_on(offscreen.render_with_deadline(
        &mesh,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("full render");
    let full_visible = full_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 50 || px[1] > 50 || px[2] > 50)
        .count();

    // Clip plane normal +Y at distance 0: fragments below the plane
    // (world Y < 0) are discarded.
    let clip = ClipPlane::new([0.0, 1.0, 0.0], 0.0);
    let cut_pixels =
        pollster::block_on(offscreen.render_clipped_with_deadline(ClippedMeshRequest {
            mesh: &mesh,
            camera: &cam,
            clip: &clip,
            spec,
            deadline: test_render_deadline(),
        }))
        .expect("cut render");
    let cut_visible = cut_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 50 || px[1] > 50 || px[2] > 50)
        .count();

    // The cut must remove the half below the plane and keep the upper half,
    // with slack for rasterizer edges.
    assert!(
        cut_visible < full_visible * 3 / 4,
        "clip did not remove pixels: full={full_visible} cut={cut_visible}"
    );
    assert!(
        cut_visible > full_visible / 8,
        "clip removed too much (expected roughly half): full={full_visible} cut={cut_visible}"
    );

    // A disabled clip plane must reproduce the full render.
    let disabled = ClipPlane::disabled();
    let identity_pixels =
        pollster::block_on(offscreen.render_clipped_with_deadline(ClippedMeshRequest {
            mesh: &mesh,
            camera: &cam,
            clip: &disabled,
            spec,
            deadline: test_render_deadline(),
        }))
        .expect("identity");
    let identity_visible = identity_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 50 || px[1] > 50 || px[2] > 50)
        .count();
    assert_eq!(
        identity_visible, full_visible,
        "disabled clip plane did not match unclipped render"
    );
}

/// The 3-pass stencil cut must produce visible output.
#[test]
fn cut_triangle_capped_renders() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");

    let cut = occluview_render::CutViewSpec {
        plane: ClipPlane::new([0.0, 1.0, 0.0], 0.0),
        cap_color: [0.0, 1.0, 0.0, 1.0],
        show_hollow: false,
    };
    let spec = dark_thumbnail_spec();
    let pixels = pollster::block_on(offscreen.render_with_cut_with_deadline(CutMeshRequest {
        mesh: &mesh,
        camera: &cam,
        cut: &cut,
        half_extent: 10.0,
        spec,
        deadline: test_render_deadline(),
    }))
    .expect("cut render");

    let non_bg = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 50 || px[1] > 50 || px[2] > 50)
        .count();
    assert!(non_bg > 0, "capped cut rendered nothing visible");
}

#[test]
fn solid_cut_paints_the_cap_of_a_closed_mesh() {
    let _gpu = gpu_test_lock();
    let mesh = closed_cube_mesh();
    let cam = camera_looking_from_negative_z();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");

    let cut = occluview_render::CutViewSpec {
        plane: ClipPlane::new([0.0, 0.0, 1.0], 0.0),
        cap_color: [0.0, 1.0, 0.0, 1.0],
        show_hollow: false,
    };
    let pixels = pollster::block_on(offscreen.render_with_cut_with_deadline(CutMeshRequest {
        mesh: &mesh,
        camera: &cam,
        cut: &cut,
        half_extent: 1.0,
        spec: dark_thumbnail_spec(),
        deadline: test_render_deadline(),
    }))
    .expect("closed solid cut render");

    let cap_pixels = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[1] > 220 && px[0] < 20 && px[2] < 20)
        .count();
    assert!(
        cap_pixels > 100,
        "solid cut did not paint a visible cap: green_pixels={cap_pixels}"
    );
}

#[test]
fn automatic_solid_cut_shows_the_cross_section() {
    let _gpu = gpu_test_lock();
    let mesh = closed_cube_mesh();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let cut = occluview_render::CutViewSpec {
        plane: ClipPlane::new([0.0, 0.0, 1.0], 0.0),
        cap_color: [0.0, 1.0, 0.0, 1.0],
        show_hollow: false,
    };
    let pixels = pollster::block_on(offscreen.render_cut_view_with_deadline(
        &mesh,
        &cut,
        dark_thumbnail_spec(),
        test_render_deadline(),
    ))
    .expect("automatic solid cut");
    let cap_pixels = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[1] > 220 && pixel[0] < 20 && pixel[2] < 20)
        .count();
    assert!(
        cap_pixels > 100,
        "the automatic section must expose its cap: {cap_pixels}"
    );
}

#[test]
fn translated_solid_cut_keeps_its_cross_section_cap() {
    let _gpu = gpu_test_lock();
    let cube = closed_cube_mesh();
    let offset = Vec3::new(100.0, -50.0, 0.0);
    let vertices = cube
        .vertices()
        .iter()
        .map(|vertex| {
            let mut vertex = *vertex;
            vertex.position = (Vec3::from_array(vertex.position) + offset).to_array();
            vertex
        })
        .collect();
    let mesh = Mesh::new(None, vertices, cube.indices().to_vec()).expect("translated cube");
    let plane = ClipPlane::new([0.0, 0.0, 1.0], 0.0);
    let cam = occluview_render::cut_camera::cut_view_camera_focused(&plane, offset, 1.0, 1.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let cut = occluview_render::CutViewSpec {
        plane,
        cap_color: [0.0, 1.0, 0.0, 1.0],
        show_hollow: false,
    };
    let pixels = pollster::block_on(offscreen.render_with_cut_with_deadline(CutMeshRequest {
        mesh: &mesh,
        camera: &cam,
        cut: &cut,
        half_extent: 1.0,
        spec: dark_thumbnail_spec(),
        deadline: test_render_deadline(),
    }))
    .expect("translated solid cut");
    let cap_pixels = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[1] > 220 && pixel[0] < 20 && pixel[2] < 20)
        .count();
    assert!(
        cap_pixels > 100,
        "translation must preserve the cross-section cap: {cap_pixels}"
    );
}

#[test]
fn disabled_solid_cut_preserves_the_uncut_mesh() {
    let _gpu = gpu_test_lock();
    let triangle = render_triangle_mesh().expect("valid triangle");
    for reversed in [false, true] {
        let vertices = triangle
            .vertices()
            .iter()
            .map(|vertex| {
                let mut vertex = *vertex;
                vertex.position[2] -= 0.5;
                vertex
            })
            .collect();
        let indices = triangle
            .indices()
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&corners| {
                if reversed {
                    [corners[0], corners[2], corners[1]]
                } else {
                    corners
                }
            })
            .collect();
        let mesh = Mesh::new(None, vertices, indices).expect("offset triangle");
        let cam = camera_looking_at_origin();
        let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
        let spec = dark_thumbnail_spec();
        let uncut = pollster::block_on(offscreen.render_with_deadline(
            &mesh,
            &cam,
            spec,
            test_render_deadline(),
        ))
        .expect("uncut mesh");
        let cut = occluview_render::CutViewSpec {
            plane: ClipPlane::disabled(),
            cap_color: [0.0, 1.0, 0.0, 1.0],
            show_hollow: false,
        };
        let disabled =
            pollster::block_on(offscreen.render_with_cut_with_deadline(CutMeshRequest {
                mesh: &mesh,
                camera: &cam,
                cut: &cut,
                half_extent: 2.0,
                spec,
                deadline: test_render_deadline(),
            }))
            .expect("disabled cut");
        assert!(
            uncut == disabled,
            "a disabled cut must preserve every pixel of the uncut mesh"
        );
    }
}

/// Renders through `render_cut_view`, which auto-frames an orthographic camera
/// along the plane normal, and checks that the solid cut (camera, clip and
/// stencil cap) produces visible output.
#[test]
fn render_cut_view_end_to_end() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let cut = occluview_render::CutViewSpec {
        plane: ClipPlane::new([0.0, 0.0, 1.0], 0.0),
        cap_color: [1.0, 0.0, 0.0, 1.0],
        show_hollow: false,
    };
    let spec = dark_thumbnail_spec();
    let pixels = pollster::block_on(offscreen.render_cut_view_with_deadline(
        &mesh,
        &cut,
        spec,
        test_render_deadline(),
    ))
    .expect("render_cut_view");
    let non_bg = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 50 || px[1] > 50 || px[2] > 50)
        .count();
    assert!(non_bg > 0, "render_cut_view produced nothing visible");
}
