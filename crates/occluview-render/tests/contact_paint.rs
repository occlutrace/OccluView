//! End-to-end tests for the occlusal contact paint path.
//! The compiled ramp must match `ContactScale::color_at`.

#![allow(clippy::expect_used)]

mod common;

use glam::Vec3;
use occluview_contact::{ContactScale, CLINICAL, LOAD_MAX_MM, LOAD_MIN_MM, TIGHTNESS};
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{
    ContactFieldTexels, ContactPaintSource, GpuCamera, GpuMeshUniform, Offscreen, PreparedScene,
    PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate, RenderDeadline, ViewportSpec,
};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

const WIDTH: usize = 64;
const HEIGHT: usize = 64;
const SIZE_PX: u16 = 64;
const DARK_TEST_BACKGROUND: [f64; 4] = [0.039, 0.039, 0.039, 1.0];
/// Quad half extent, inside the orthographic frame's +/-1.
const QUAD_HALF: f32 = 0.9;
/// Signed field at the quad's left and right edge, mm.
const FIELD_LEFT_MM: f32 = -0.30;
const FIELD_RIGHT_MM: f32 = 0.10;
/// Far gap edge, widened from the paper law so the fade spans several pixels.
const PAINT_FAR_MM: f32 = 0.04;
const FAR_FADE_MM: f32 = 0.04;

const PAINTED_PX: usize = 4;
const MID_RAMP_PX: usize = 26;
const FEATHER_PX: usize = 49;
const BARE_PX: usize = 59;
const SAMPLE_ROW: usize = HEIGHT / 2;

// Stops copied by hand: render must not depend on the metrology crate.

/// Touch stop, the lightest contact.
const TOUCH_STOP_OKLAB: [f32; 4] = [0.0, 0.488_198_3, -0.021_281_0, -0.216_120_2];
/// Expected sRGB of `TOUCH_STOP_OKLAB`.
const TOUCH_STOP_SRGB: [u8; 3] = [29, 78, 216];

/// Load stop at -0.22 mm.
const LOAD_STOP_OKLAB: [f32; 4] = [-0.22, 0.629_783_1, 0.189_664_2, 0.100_125_4];
/// Expected sRGB of `LOAD_STOP_OKLAB`.
const LOAD_STOP_SRGB: [u8; 3] = [239, 62, 54];
/// Load stop with its depth moved.
const TIGHTENED_LOAD_STOP_OKLAB: [f32; 4] = [-0.10, 0.629_783_1, 0.189_664_2, 0.100_125_4];

fn gpu_test_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    common::ensure_test_runtime_dir();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .expect("contact-paint GPU test lock is not poisoned")
}

fn test_render_deadline() -> RenderDeadline {
    RenderDeadline::after(Duration::from_secs(5))
}

fn viewport_spec() -> ViewportSpec {
    ViewportSpec {
        size_px: [SIZE_PX, SIZE_PX],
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

/// A quad facing the camera, with a linear field from `FIELD_LEFT_MM` to `FIELD_RIGHT_MM`.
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

/// The field, in vertex-buffer order (`field_quad`).
fn field_values() -> [f32; 4] {
    [FIELD_LEFT_MM, FIELD_RIGHT_MM, FIELD_RIGHT_MM, FIELD_LEFT_MM]
}

fn packed_field(values: &[f32]) -> Arc<ContactFieldTexels> {
    Arc::new(ContactFieldTexels::from_values(values, 4).expect("four values pack into one row"))
}

/// The signed field a fragment at column `x` interpolates to, from the quad's gradient.
fn field_at_column(x: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let ndc = (x as f32 + 0.5) / WIDTH as f32 * 2.0 - 1.0;
    let across = (ndc + QUAD_HALF) / (2.0 * QUAD_HALF);
    FIELD_LEFT_MM + (FIELD_RIGHT_MM - FIELD_LEFT_MM) * across
}

/// A uniform that paints `stops`. The measured-map flag stays off so contact paint
/// mixes into the base colour instead of replacing it.
fn contact_uniform(stops: &[[f32; 4]]) -> GpuMeshUniform {
    let mut uniform = GpuMeshUniform::identity();
    let copied = uniform.set_contact_paint(4, PAINT_FAR_MM, FAR_FADE_MM, stops);
    assert_eq!(copied, stops.len(), "the fixture's ramp must fit the table");
    uniform
}

/// The same layer with no contact field painted.
fn bare_uniform() -> GpuMeshUniform {
    GpuMeshUniform::identity()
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

/// Compare shade and hue, since the specular is additive in linear space.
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
    // A highlight may brighten a mark but must not reorder its channels.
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

/// The painted band takes the stop colour and the edge between them is a fade.
#[test]
fn a_contact_field_paints_the_stop_colour_and_leaves_the_rest_bare() {
    let _gpu = gpu_test_lock();

    assert!(
        field_at_column(PAINTED_PX) <= LOAD_STOP_OKLAB[0],
        "the painted column must clamp to the load stop"
    );
    assert!(
        field_at_column(FEATHER_PX) > 0.0 && field_at_column(FEATHER_PX) < PAINT_FAR_MM,
        "the feather column must sit inside the far band"
    );
    assert!(
        field_at_column(BARE_PX) > PAINT_FAR_MM,
        "the bare column must be past the painted band"
    );

    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mesh = field_quad();
    let stops = [TOUCH_STOP_OKLAB, LOAD_STOP_OKLAB];

    let painted = render(
        &offscreen,
        &prepare(
            &offscreen,
            &mesh,
            &contact_uniform(&stops),
            Some(ContactPaintSource::new(packed_field(&field_values()), 1)),
        ),
    );
    let bare = render(
        &offscreen,
        &prepare(&offscreen, &mesh, &bare_uniform(), None),
    );

    let deep = pixel(&painted, PAINTED_PX, SAMPLE_ROW);
    assert_stop_colour(deep, LOAD_STOP_SRGB, "the fully painted band");

    // A field must not shade what it does not paint.
    let bare_with_field = pixel(&painted, BARE_PX, SAMPLE_ROW);
    let bare_without_field = pixel(&bare, BARE_PX, SAMPLE_ROW);
    assert_eq!(
        bare_with_field, bare_without_field,
        "a vertex outside the painted band must render exactly as it does without a field"
    );
    assert!(
        channel_gap(deep, bare_without_field) > 8,
        "the painted band must actually differ from the bare surface: {deep:?} vs \
         {bare_without_field:?}"
    );

    let feather = pixel(&painted, FEATHER_PX, SAMPLE_ROW);
    // Touch stop under the same shade factor, read off the deepest painted pixel.
    let shade = f64::from(deep[0]) / f64::from(LOAD_STOP_SRGB[0]);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let touch_shaded: [u8; 3] =
        TOUCH_STOP_SRGB.map(|channel| (f64::from(channel) * shade).round() as u8);
    assert!(
        channel_gap(feather, bare_without_field) > 8 && channel_gap(feather, deep) > 8,
        "the feather pixel {feather:?} must differ from both the bare surface and the \
         fully painted band"
    );
    for channel in 0..3 {
        let low = i32::from(touch_shaded[channel].min(bare_without_field[channel])) - 6;
        let high = i32::from(touch_shaded[channel].max(bare_without_field[channel])) + 6;
        assert!(
            (low..=high).contains(&i32::from(feather[channel])),
            "the feather pixel {feather:?} is not a blend of the bare surface \
             {bare_without_field:?} and the touch stop {touch_shaded:?}"
        );
    }
    assert!(
        i32::from(feather[1]) > i32::from(deep[1]) + 8
            && i32::from(feather[1]) < i32::from(bare_without_field[1]) - 8,
        "the feather's green channel must lie between the load stop and the bare surface"
    );
}

/// Moving the load stop repaints from the uniform alone; the field re-uploads only
/// on a new revision.
#[test]
fn moving_the_load_stop_repaints_without_re_uploading_the_field() {
    let _gpu = gpu_test_lock();

    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mesh = field_quad();
    let field = packed_field(&field_values());
    let topology = PreparedSceneTopology::from_mesh(&mesh);
    let mut scene = prepare(
        &offscreen,
        &mesh,
        &contact_uniform(&[TOUCH_STOP_OKLAB, LOAD_STOP_OKLAB]),
        Some(ContactPaintSource::new(Arc::clone(&field), 1)),
    );

    let before = render(&offscreen, &scene);
    let mid = pixel(&before, MID_RAMP_PX, SAMPLE_ROW);
    assert!(
        channel_gap(mid, LOAD_STOP_SRGB) > 8,
        "the mid-ramp column must interpolate between the stops, not clamp to the load stop: \
         {mid:?}"
    );

    assert!(
        scene.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology,
                uniform: contact_uniform(&[TOUCH_STOP_OKLAB, TIGHTENED_LOAD_STOP_OKLAB]),
                visible: true,
                wireframe: false,
                contact: Some(ContactPaintSource::new(Arc::clone(&field), 1)),
            }],
        ),
        "a uniform-only update must reconcile onto the same topology"
    );
    let tightened = render(&offscreen, &scene);
    let tightened_mid = pixel(&tightened, MID_RAMP_PX, SAMPLE_ROW);
    assert!(
        channel_gap(tightened_mid, mid) > 8,
        "moving the load stop must change the ramp: {mid:?} -> {tightened_mid:?}"
    );
    assert_stop_colour(
        tightened_mid,
        LOAD_STOP_SRGB,
        "the tightened load stop clamps the mid-ramp depth",
    );

    // Same revision: a different field is ignored.
    let cleared = packed_field(&[0.5; 4]);
    assert!(
        scene.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology,
                uniform: contact_uniform(&[TOUCH_STOP_OKLAB, TIGHTENED_LOAD_STOP_OKLAB]),
                visible: true,
                wireframe: false,
                contact: Some(ContactPaintSource::new(cleared, 1)),
            }],
        ),
        "an update that changes nothing it promised to change still reconciles"
    );
    let unchanged = render(&offscreen, &scene);
    assert_eq!(
        pixel(&unchanged, MID_RAMP_PX, SAMPLE_ROW),
        tightened_mid,
        "a field published under the revision already bound must not be re-uploaded"
    );

    assert!(
        scene.update(
            offscreen.renderer(),
            &[PreparedSceneUpdate {
                topology,
                uniform: contact_uniform(&[TOUCH_STOP_OKLAB, TIGHTENED_LOAD_STOP_OKLAB]),
                visible: true,
                wireframe: false,
                contact: Some(ContactPaintSource::new(packed_field(&[0.5; 4]), 2)),
            }],
        ),
        "a new field revision reconciles onto the same topology"
    );
    let cleared_pixels = render(&offscreen, &scene);
    let bare = render(
        &offscreen,
        &prepare(&offscreen, &mesh, &bare_uniform(), None),
    );
    assert_eq!(
        pixel(&cleared_pixels, MID_RAMP_PX, SAMPLE_ROW),
        pixel(&bare, MID_RAMP_PX, SAMPLE_ROW),
        "a field of sentinels must paint nothing, exactly like no field at all"
    );
}

/// The compiled stop table paints the colour the CPU reads, column by column.
/// Nothing in the type system connects the shader to [`ContactScale::color_at`].
#[test]
fn the_compiled_stop_table_paints_the_colour_the_cpu_reads() {
    let _gpu = gpu_test_lock();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mesh = field_quad();
    let field_width = u32::try_from(field_values().len()).expect("four corner values");

    let mut compared = 0_usize;
    for law in [&TIGHTNESS, &CLINICAL] {
        for load in [LOAD_MIN_MM, law.load_mm, LOAD_MAX_MM] {
            let scale = ContactScale::new(law, load);
            let table = scale.stop_table();
            let stops = &table.stops[..table.count as usize];
            let mut uniform = GpuMeshUniform::identity();
            // `ramp[2]` and `ramp[3]` are the two gap edges.
            let copied =
                uniform.set_contact_paint(field_width, table.ramp[2], table.ramp[3], stops);
            assert_eq!(
                copied,
                stops.len(),
                "{} at {load} mm: the whole compiled ramp must reach the shader",
                law.id
            );
            let pixels = render(
                &offscreen,
                &prepare(
                    &offscreen,
                    &mesh,
                    &uniform,
                    Some(ContactPaintSource::new(packed_field(&field_values()), 1)),
                ),
            );

            for x in 0..WIDTH {
                let value = f64::from(field_at_column(x));
                // Past the quad's own edges the pixels are background, not paint.
                if !(f64::from(FIELD_LEFT_MM)..=f64::from(FIELD_RIGHT_MM)).contains(&value) {
                    continue;
                }
                let cpu = scale.color_at(value);
                if cpu[3] != u8::MAX {
                    continue;
                }
                assert_stop_colour(
                    pixel(&pixels, x, SAMPLE_ROW),
                    [cpu[0], cpu[1], cpu[2]],
                    &format!("{} at {load} mm, column {x} ({value:.4} mm)", law.id),
                );
                compared += 1;
            }
        }
    }
    assert!(
        compared > 40,
        "the sweep compared {compared} opaque columns; the fixture stopped covering the ramp"
    );
}
