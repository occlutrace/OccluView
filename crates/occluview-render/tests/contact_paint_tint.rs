//! Contact paint under a strongly non-neutral layer tint.

#![allow(
    clippy::expect_used,
    reason = "contact paint tests assert rendered band colors with expectations"
)]

mod common;

use std::sync::{Arc, MutexGuard};

use glam::Vec3;

use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{
    ContactFieldTexels, ContactPaintSource, GpuCamera, GpuMeshUniform, Offscreen, PreparedScene,
    PreparedSceneSource, ViewportSpec,
};

use common::{DARK_TEST_BACKGROUND, SIZE, test_render_deadline};

const WIDTH: usize = 64;

const HEIGHT: usize = 64;

const QUAD_HALF: f32 = 0.9;

const FIELD_LEFT_MM: f32 = -0.30;

const FIELD_RIGHT_MM: f32 = 0.10;

const PAINT_FAR_MM: f32 = 0.04;

const FAR_FADE_MM: f32 = 0.04;

const PAINTED_PX: usize = 4;

const BARE_PX: usize = 59;

const SAMPLE_ROW: usize = HEIGHT / 2;

const NEUTRAL_TINT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// Red-dominant tint: green and blue drop to 15%, far past an 8-bit rounding step.
const NON_NEUTRAL_TINT: [f32; 4] = [1.0, 0.15, 0.15, 1.0];

const TOUCH_STOP_OKLAB: [f32; 4] = [0.0, 0.488_198_3, -0.021_281_0, -0.216_120_2];

const LOAD_STOP_OKLAB: [f32; 4] = [-0.22, 0.629_783_1, 0.189_664_2, 0.100_125_4];

const LOAD_STOP_SRGB: [u8; 3] = [239, 62, 54];

fn gpu_test_lock() -> MutexGuard<'static, ()> {
    common::gpu_test_lock_for("contact paint GPU test lock is not poisoned")
}

fn viewport_spec() -> ViewportSpec {
    ViewportSpec {
        size_px: [SIZE, SIZE],
        background: DARK_TEST_BACKGROUND,
    }
}

fn orthographic_camera() -> GpuCamera {
    GpuCamera::new(
        glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO, Vec3::Y),
        glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0),
        Vec3::Z,
        Vec3::new(0.0, 0.0, 2.0),
    )
}

fn field_quad() -> Mesh {
    let mut builder = MeshBuilder::new();
    let mut corner =
        |x: f32, y: f32| builder.push_vertex(Vertex::at(Vec3::new(x, y, 0.0)).with_normal(Vec3::Z));
    let bottom_left = corner(-QUAD_HALF, -QUAD_HALF);
    let bottom_right = corner(QUAD_HALF, -QUAD_HALF);
    let top_right = corner(QUAD_HALF, QUAD_HALF);
    let top_left = corner(-QUAD_HALF, QUAD_HALF);
    builder.push_triangle(bottom_left, bottom_right, top_right);
    builder.push_triangle(bottom_left, top_right, top_left);
    builder.build().expect("a quad is a mesh")
}

fn field_values() -> [f32; 4] {
    [FIELD_LEFT_MM, FIELD_RIGHT_MM, FIELD_RIGHT_MM, FIELD_LEFT_MM]
}

fn packed_field() -> Arc<ContactFieldTexels> {
    Arc::new(ContactFieldTexels::from_values(&field_values(), 4).expect("four values pack"))
}

fn field_at_column(x: usize) -> f32 {
    #[allow(
        clippy::cast_precision_loss,
        reason = "pixel column index converts to f32 for shader coordinate math"
    )]
    let ndc = (x as f32 + 0.5) / WIDTH as f32 * 2.0 - 1.0;
    let across = (ndc + QUAD_HALF) / (2.0 * QUAD_HALF);
    FIELD_LEFT_MM + (FIELD_RIGHT_MM - FIELD_LEFT_MM) * across
}

fn painted_uniform(tint: [f32; 4]) -> GpuMeshUniform {
    let mut uniform = GpuMeshUniform {
        tint,
        opacity: 1.0,
        ..GpuMeshUniform::identity()
    };
    let stops = [TOUCH_STOP_OKLAB, LOAD_STOP_OKLAB];
    let copied = uniform.set_contact_paint(4, PAINT_FAR_MM, FAR_FADE_MM, &stops);
    assert_eq!(copied, stops.len(), "the fixture's ramp must fit the table");
    uniform
}

fn bare_uniform(tint: [f32; 4]) -> GpuMeshUniform {
    GpuMeshUniform {
        tint,
        opacity: 1.0,
        ..GpuMeshUniform::identity()
    }
}

fn prepare(
    offscreen: &Offscreen,
    mesh: &Mesh,
    uniform: &GpuMeshUniform,
    contact: Option<ContactPaintSource>,
) -> PreparedScene {
    offscreen.prepare_scene(&[PreparedSceneSource {
        mesh,
        uniform: *uniform,
        visible: true,
        wireframe: false,
        contact,
    }])
}

fn render(offscreen: &Offscreen, scene: &PreparedScene) -> Vec<u8> {
    pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        scene,
        &orthographic_camera(),
        viewport_spec(),
        test_render_deadline(),
    ))
    .expect("a prepared viewport renders")
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 3] {
    let at = (y * WIDTH + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

fn channel_gap(left: [u8; 3], right: [u8; 3]) -> i32 {
    (0..3)
        .map(|channel| i32::from(left[channel]) - i32::from(right[channel]))
        .map(i32::abs)
        .max()
        .expect("three channels")
}

/// Compare shade and hue; a highlight brightens the ramp color.
fn assert_stop_colour(actual: [u8; 3], expected: [u8; 3], what: &str) {
    let dominant = (0..3)
        .max_by_key(|channel| expected[*channel])
        .expect("three channels");
    let shade = f64::from(actual[dominant]) / f64::from(expected[dominant]);
    assert!(
        (0.90..=1.10).contains(&shade),
        "{what}: {actual:?} is not on the ramp at all (shade {shade:.3} of {expected:?})"
    );
    for channel in 0..3 {
        let want = f64::from(expected[channel]) * shade;
        assert!(
            (want - f64::from(actual[channel])).abs() <= 9.0,
            "{what}: channel {channel} of {actual:?} is not {expected:?} shaded by \
             {shade:.3} plus a highlight — the shader changed the ramp's colour"
        );
    }
    for outer in 0..3 {
        for inner in 0..3 {
            if expected[outer] <= expected[inner].saturating_add(9) {
                continue;
            }
            assert!(
                actual[outer] > actual[inner],
                "{what}: {actual:?} reorders channels {outer} and {inner} against \
                 {expected:?}; the highlight moved the hue and the legend does not \
                 describe this pixel"
            );
        }
    }
}

#[test]
fn a_non_neutral_layer_tint_does_not_recolour_contact_paint() {
    let _gpu = gpu_test_lock();

    assert!(
        field_at_column(PAINTED_PX) <= LOAD_STOP_OKLAB[0],
        "the painted column must clamp to the load stop, so its paint weight is 1"
    );
    assert!(
        field_at_column(BARE_PX) > PAINT_FAR_MM,
        "the bare column must be outside the paint gate"
    );

    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mesh = field_quad();
    let contact = || Some(ContactPaintSource::new(packed_field(), 1));

    let neutral_painted = render(
        &offscreen,
        &prepare(&offscreen, &mesh, &painted_uniform(NEUTRAL_TINT), contact()),
    );
    let tinted_painted = render(
        &offscreen,
        &prepare(
            &offscreen,
            &mesh,
            &painted_uniform(NON_NEUTRAL_TINT),
            contact(),
        ),
    );
    let neutral_bare = render(
        &offscreen,
        &prepare(&offscreen, &mesh, &bare_uniform(NEUTRAL_TINT), None),
    );
    let tinted_bare = render(
        &offscreen,
        &prepare(&offscreen, &mesh, &bare_uniform(NON_NEUTRAL_TINT), None),
    );

    let neutral_paint = pixel(&neutral_painted, PAINTED_PX, SAMPLE_ROW);
    let tinted_paint = pixel(&tinted_painted, PAINTED_PX, SAMPLE_ROW);
    assert_eq!(
        tinted_paint, neutral_paint,
        "at paint weight 1 the contact ramp must reach the lit color unmodified by the layer \
         tint; expected exactly the neutral-tint pixel {neutral_paint:?}"
    );
    assert_stop_colour(
        tinted_paint,
        LOAD_STOP_SRGB,
        "the fully painted band under a non-neutral tint",
    );

    let neutral_bare_pixel = pixel(&neutral_bare, BARE_PX, SAMPLE_ROW);
    let tinted_bare_pixel = pixel(&tinted_bare, BARE_PX, SAMPLE_ROW);
    assert!(
        channel_gap(tinted_bare_pixel, neutral_bare_pixel) > 8,
        "fixture: the non-neutral tint must change the unmarked material: \
         {neutral_bare_pixel:?} -> {tinted_bare_pixel:?}"
    );
    assert!(
        channel_gap(tinted_paint, tinted_bare_pixel) > 8,
        "the tinted contact band must still stand apart from the tinted bare material: \
         {tinted_paint:?} against {tinted_bare_pixel:?}"
    );
}
