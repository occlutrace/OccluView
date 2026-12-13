//! Golden-image and feature tests for the offscreen renderer.
//!
//! `golden_triangle_matches_baseline` renders the fixed 64x64 one-triangle
//! scene through `Offscreen` on a software rasterizer (Lavapipe on Linux CI,
//! WARP on the Windows runner, both selected in `.github/workflows/ci.yml`)
//! and compares RGBA8 output to the committed PNG within `TOLERANCE`.
//!
//! A missing baseline fails the test. Regenerate it with the ignored
//! `regenerate_golden_triangle` after an intentional shader change, then
//! commit the new PNG with a clear visual justification.

#![allow(clippy::expect_used)]

mod common;

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, identity_uniform,
    test_render_deadline, DARK_TEST_BACKGROUND, SIZE,
};
use glam::Vec3;
use occluview_core::test_support::render_triangle_mesh;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{GpuMeshUniform, Offscreen, PreparedSceneSource, ThumbnailSpec, ViewportSpec};

const TOLERANCE: u8 = 8; // per-channel diff allowed
const TRANSPARENT_THUMBNAIL_BACKGROUND: [f64; 4] = [0.0, 0.0, 0.0, 0.0];

fn render_to_pixels() -> Vec<u8> {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    pollster::block_on(offscreen.render_with_deadline(
        &mesh,
        &cam,
        dark_thumbnail_spec(),
        test_render_deadline(),
    ))
    .expect("render")
}

fn pixel_at(pixels: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
    let start = (y * width + x) * 4;
    &pixels[start..start + 4]
}

#[test]
fn default_thumbnail_background_is_transparent() {
    let spec = ThumbnailSpec::default();
    for (actual, expected) in spec
        .background
        .into_iter()
        .zip(TRANSPARENT_THUMBNAIL_BACKGROUND)
    {
        assert!((actual - expected).abs() < f64::EPSILON);
    }
}

/// Writes `tests/golden/baselines/triangle.png` from the current renderer.
#[test]
#[ignore = "regenerates the committed golden baseline; run only after an intentional shader change"]
fn regenerate_golden_triangle() {
    let pixels = render_to_pixels();
    let baseline_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/baselines");
    let baseline_path = format!("{baseline_dir}/triangle.png");
    let img =
        image::RgbaImage::from_raw(u32::from(SIZE), u32::from(SIZE), pixels).expect("rgba buffer");
    img.save(&baseline_path).expect("write golden baseline");
}

#[test]
fn golden_triangle_matches_baseline() {
    let pixels = render_to_pixels();
    let baseline_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/baselines");
    let baseline_path = format!("{baseline_dir}/triangle.png");
    let baseline_bytes = std::fs::read(&baseline_path).expect("golden baseline is committed");
    let baseline = image::load_from_memory(&baseline_bytes)
        .expect("baseline PNG decodes")
        .to_rgba8()
        .to_vec();

    assert_eq!(
        pixels.len(),
        baseline.len(),
        "rendered size differs from baseline"
    );
    let mut max_diff = 0u8;
    let mut diffs_above = 0usize;
    for (a, b) in pixels.iter().zip(baseline.iter()) {
        let d = a.abs_diff(*b);
        if d > TOLERANCE {
            diffs_above += 1;
        }
        if d > max_diff {
            max_diff = d;
        }
    }
    // Allow a small fraction of pixels to exceed tolerance (antialiasing edges,
    // rasterization differences between GPU vendors).
    let total_pixels = usize::from(SIZE) * usize::from(SIZE);
    let diff_basis_points = diffs_above * 10_000 / total_pixels;
    assert!(
        diffs_above * 20 < total_pixels,
        "golden mismatch: {diffs_above}/{total_pixels} pixels ({}.{:02}%) exceed tolerance {TOLERANCE}, max_diff={max_diff}",
        diff_basis_points / 100,
        diff_basis_points % 100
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

/// A shallow dome in one uniform colour.
///
/// The curvature is required: a flat triangle has uniform luminance under any
/// lighting, so a shading test built on one would pass whatever the shader did.
/// The raised centre makes the normals, and therefore the shading, vary across
/// the surface.
fn colored_dome_mesh(color: [u8; 4]) -> Mesh {
    const RING: usize = 12;
    let mut builder = MeshBuilder::new();
    let apex = builder.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.0, 0.45))
            .with_normal(Vec3::Z)
            .with_color(color),
    );
    let rim: Vec<u32> = (0..RING)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let angle = std::f32::consts::TAU * step as f32 / RING as f32;
            let position = Vec3::new(0.6 * angle.cos(), 0.6 * angle.sin(), 0.0);
            builder.push_vertex(
                Vertex::at(position)
                    .with_normal((position + Vec3::Z * 0.35).normalize())
                    .with_color(color),
            )
        })
        .collect();
    for step in 0..RING {
        builder.push_triangle(apex, rim[step], rim[(step + 1) % RING]);
    }
    builder.build().expect("valid dome mesh")
}

/// A measured map must keep its exact hue and still be shaded.
/// Also covers the uniform offset that carries the `measured_map` flag.
#[test]
fn a_measured_map_keeps_its_hue_and_its_shading() {
    let _gpu = gpu_test_lock();
    let color = [24u8, 200, 64, 255];
    let mesh = colored_dome_mesh(color);
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");

    let render = |measured_map: u32| {
        let uniform = GpuMeshUniform {
            measured_map,
            ..identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0)
        };
        let entries = [occluview_render::SceneDrawEntry {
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

    let map_pixels = render(1);
    let lit_pixels = render(0);

    let background = DARK_TEST_BACKGROUND;
    let is_background = |px: &[u8]| {
        (f64::from(px[0]) / 255.0 - background[0]).abs() < 0.02
            && (f64::from(px[1]) / 255.0 - background[1]).abs() < 0.02
    };

    let mut covered = 0usize;
    let mut brightest = 0u8;
    let mut darkest = 255u8;
    for px in map_pixels.as_chunks::<4>().0 {
        if is_background(px) {
            continue;
        }
        covered += 1;
        // Shading scales channels equally, so the hue ordering must survive.
        assert!(
            px[1] > px[2] && px[2] > px[0],
            "the measured hue did not survive: {px:?}"
        );
        brightest = brightest.max(px[1]);
        darkest = darkest.min(px[1]);
    }
    assert!(covered > 50, "the mapped triangle rendered almost nothing");
    assert!(
        brightest.saturating_sub(darkest) > 8,
        "a measured map must still be shaded: the surface came out flat \
         ({darkest}..{brightest}), an unreadable blob"
    );

    let differs_from_plain_lit = lit_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(map_pixels.as_chunks::<4>().0.iter())
        .any(|(lit, mapped)| !is_background(mapped) && lit[..3] != mapped[..3]);
    assert!(
        differs_from_plain_lit,
        "the mapped pass must differ from the ordinary lit one, or this proves nothing"
    );
}
