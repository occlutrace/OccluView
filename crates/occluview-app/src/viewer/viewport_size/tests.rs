//! Tests for render target extent selection and clamping.

use super::*;

#[test]
fn desired_render_extent_clamps_to_reasonable_bounds() {
    assert_eq!(
        desired_render_extent_px(egui::vec2(120.0, 180.0), 1.0),
        Some([256, 384])
    );
    assert_eq!(
        desired_render_extent_px(egui::vec2(3200.0, 1800.0), 1.0),
        Some([2560, 1440])
    );
    assert_eq!(
        desired_render_extent_px(egui::vec2(400.0, 500.0), 2.0),
        Some([800, 1000])
    );
}

#[test]
fn a_fullscreen_4k_viewport_keeps_its_shape() {
    // 4K arrives both as raw pixels and as points at the 1.5x Windows scale.
    for (points, scale) in [
        (egui::vec2(3840.0, 2160.0), 1.0),
        (egui::vec2(2560.0, 1440.0), 1.5),
    ] {
        let [width, height] = desired_render_extent_px(points, scale).unwrap_or([0, 0]);
        assert!(
            width > 0 && height > 0,
            "a 4K viewport must have a render extent"
        );
        let asked = f64::from(points.x) / f64::from(points.y);
        let got = f64::from(width) / f64::from(height);
        assert!(
            (asked - got).abs() < 0.01,
            "a {points:?} viewport at {scale}x rendered at {width}x{height}: \
             {got:.3} against the {asked:.3} it is painted into"
        );
        assert!(
            width <= 2560 && height <= 2560,
            "{width}x{height} is over the ceiling"
        );
    }
}

/// Widest aspect the bounds can express: ceiling over floor.
const EXPRESSIBLE_ASPECT: f64 = MAX_RENDER_EXTENT_PX as f64 / MIN_RENDER_EXTENT_PX as f64;

#[test]
fn every_viewport_shape_survives_the_bounds() {
    for width in [300.0_f32, 800.0, 1920.0, 2560.0, 3840.0, 5120.0] {
        for height in [300.0_f32, 600.0, 1080.0, 1440.0, 2160.0] {
            let asked = f64::from(width) / f64::from(height);
            if !(1.0 / EXPRESSIBLE_ASPECT..=EXPRESSIBLE_ASPECT).contains(&asked) {
                continue;
            }
            let points = egui::vec2(width, height);
            let [got_width, got_height] = desired_render_extent_px(points, 1.0).unwrap_or([0, 0]);
            assert!(
                got_width > 0 && got_height > 0,
                "{points:?} must have a render extent"
            );
            let got = f64::from(got_width) / f64::from(got_height);
            assert!(
                (asked - got).abs() / asked < 0.02,
                "{width}x{height} rendered at {got_width}x{got_height}: \
                 {got:.3} against {asked:.3}"
            );
            assert!(
                (256..=2560).contains(&got_width) && (256..=2560).contains(&got_height),
                "{got_width}x{got_height} left the bounds"
            );
        }
    }
}

#[test]
fn a_viewport_too_long_for_the_bounds_lands_on_them_rather_than_degenerating() {
    let [width, height] =
        desired_render_extent_px(egui::vec2(3840.0, 300.0), 1.0).unwrap_or([0, 0]);

    assert_eq!(
        [width, height],
        [MAX_RENDER_EXTENT_PX, MIN_RENDER_EXTENT_PX]
    );
    assert!(
        f64::from(3840.0_f32 / 300.0) > EXPRESSIBLE_ASPECT,
        "this fixture is only interesting while it is past what the bounds can express"
    );
}

#[test]
fn an_overflowing_product_is_refused_rather_than_a_zero_size_target() {
    // An infinite product would ride the shared scale to NaN.
    assert_eq!(
        desired_render_extent_px(egui::vec2(f32::MAX, 1080.0), 2.0),
        None
    );
    assert_eq!(
        desired_render_extent_px(egui::vec2(f32::MAX, f32::MAX), 2.0),
        None
    );
}

#[test]
fn a_tiny_finite_viewport_keeps_its_aspect_without_an_overflowing_scale() {
    let [width, height] = desired_render_extent_px(egui::vec2(1.0e-30, 1.0), 1.0).unwrap_or([0, 0]);
    assert_eq!(
        [width, height],
        [MIN_RENDER_EXTENT_PX, MAX_RENDER_EXTENT_PX]
    );
}

#[test]
fn render_extent_change_uses_threshold() {
    assert!(!render_extent_change_requires_rerender(
        [512, 384],
        [530, 400]
    ));
    assert!(render_extent_change_requires_rerender(
        [512, 384],
        [544, 400]
    ));
    assert!(render_extent_change_requires_rerender(
        [512, 384],
        [530, 416]
    ));
}

#[test]
fn non_finite_or_non_positive_viewport_inputs_are_refused() {
    assert_eq!(
        desired_render_extent_px(egui::vec2(f32::NAN, 100.0), 1.0),
        None
    );
    assert_eq!(
        desired_render_extent_px(egui::vec2(100.0, f32::INFINITY), 1.0),
        None
    );
    assert_eq!(desired_render_extent_px(egui::vec2(0.0, 100.0), 1.0), None);
    assert_eq!(desired_render_extent_px(egui::vec2(100.0, -1.0), 1.0), None);
    assert_eq!(
        desired_render_extent_px(egui::vec2(100.0, 100.0), 0.0),
        None
    );
    assert_eq!(
        desired_render_extent_px(egui::vec2(100.0, 100.0), f32::NAN),
        None
    );
}
