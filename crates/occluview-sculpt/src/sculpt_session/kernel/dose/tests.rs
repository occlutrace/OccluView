use super::*;

#[test]
fn compounded_share_saturates_at_full_strength_and_non_finite_input() {
    assert_eq!(compounded_share(0.5, 1.0), 0.5);
    assert_eq!(compounded_share(2.0, 1.0), 1.0);
    assert_eq!(compounded_share(0.0, 0.5), 0.0);
    assert_eq!(compounded_share(f64::NAN, 0.5), 0.0);
    assert_eq!(compounded_share(f64::INFINITY, 0.5), 0.0);
}

#[test]
fn layer_depth_scales_with_radius_and_clamps_strength() {
    assert_eq!(layer_depth_mm(1.0, 1.0), 0.12);
    assert_eq!(layer_depth_mm(2.0, 1.0), 0.24);
    assert_eq!(layer_depth_mm(1.0, 2.5), 0.12);
    assert_eq!(layer_depth_mm(1.0, -1.0), 0.0);
    assert_eq!(layer_depth_mm(1.0, f64::NAN), 0.0);
}

#[test]
fn smooth_rate_is_bounded_and_zero_for_nan_strength() {
    assert_eq!(smooth_rate(f64::NAN), 0.0);
    assert_eq!(smooth_rate(-1.0), 0.0);
    assert_eq!(smooth_rate(1.0), 0.55);
    assert_eq!(smooth_rate(0.0), 0.0);
    assert_eq!(smooth_rate(2.0), smooth_rate(1.0));
}

#[test]
fn compounded_share_compounds_below_full_strength() {
    let share = compounded_share(2.0, 0.5);
    assert!((share - 0.75).abs() < 1e-12);
    assert_eq!(compounded_share(0.5, 2.0), 0.5);
}
