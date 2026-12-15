use occluview_align::{Orientation, RampMode};

use super::{
    fit_inputs_changed, AlignSettings, DEFAULT_TOLERANCE_MM, DISPLAY_MAX_MM,
    WORKING_SCALE_MIN_MM,
};

#[test]
fn the_window_opens_with_a_fixed_hundred_micrometre_range() {
    let settings = AlignSettings::default();
    assert!(
        (settings.scale_mm - DISPLAY_MAX_MM).abs() < f64::EPSILON,
        "the display maximum must open at the tightest standard range, got {}",
        settings.scale_mm
    );
    assert_eq!(settings.min_display_mm, 0.0);
    assert!(
        (settings.tolerance_mm - DEFAULT_TOLERANCE_MM).abs() < f64::EPSILON,
        "the nominal band must open at the one that goes with it, got {}",
        settings.tolerance_mm
    );
    assert_eq!(settings.ramp_mode, RampMode::Magnitude);
    assert!(
        settings.scale_mm <= DISPLAY_MAX_MM,
        "the initial range must stay inside the 100-micrometre display maximum"
    );
}

#[test]
fn a_persisted_wide_range_is_clamped_before_colouring() {
    let settings = AlignSettings {
        scale_mm: 100.0,
        ..AlignSettings::default()
    };
    assert_eq!(settings.ramp().scale_mm, DISPLAY_MAX_MM);
}

#[test]
fn nonfinite_heatmap_limits_cannot_panic_or_reach_the_colour_ramp() {
    for (scale_mm, min_display_mm) in [
        (f64::NAN, 0.0),
        (0.05, f64::NAN),
        (f64::INFINITY, f64::NEG_INFINITY),
        (f64::NEG_INFINITY, f64::INFINITY),
    ] {
        let settings = AlignSettings {
            scale_mm,
            min_display_mm,
            ..AlignSettings::default()
        };
        let ramp = settings.ramp();
        assert!(ramp.scale_mm.is_finite());
        assert!(ramp.min_mm.is_finite());
        assert!((WORKING_SCALE_MIN_MM..=DISPLAY_MAX_MM).contains(&ramp.scale_mm));
        assert!((WORKING_SCALE_MIN_MM..=ramp.scale_mm).contains(&ramp.min_mm));
    }
}

#[test]
fn the_manual_display_range_is_absolute_zero_to_one_tenth() {
    let zero = AlignSettings {
        scale_mm: -1.0,
        ..AlignSettings::default()
    };
    assert_eq!(zero.ramp().scale_mm, WORKING_SCALE_MIN_MM);

    let above = AlignSettings {
        scale_mm: 1.0,
        ..AlignSettings::default()
    };
    assert_eq!(above.ramp().scale_mm, DISPLAY_MAX_MM);
}

#[test]
fn optimizer_inputs_invalidate_a_refined_match_but_display_inputs_do_not() {
    let base = AlignSettings::default();

    let mut radius = base;
    radius.influence_radius_mm = 4.0;
    assert!(fit_inputs_changed(base, radius));

    let mut orientation = base;
    orientation.orientation = Orientation::Inverted;
    assert!(fit_inputs_changed(base, orientation));

    let mut display = base;
    display.scale_mm = DEFAULT_TOLERANCE_MM;
    display.show_deviation = false;
    assert!(!fit_inputs_changed(base, display));
}

#[test]
fn a_minimum_above_the_display_maximum_clamps_to_the_maximum() {
    let settings = AlignSettings {
        scale_mm: 0.05,
        min_display_mm: 0.08,
        ..AlignSettings::default()
    };
    let (min_mm, scale_mm) = settings.display_limits();
    assert_eq!((min_mm, scale_mm), (0.05, 0.05));
}

#[test]
fn best_fit_runs_the_full_search_not_a_local_only_refinement() {
    let settings = AlignSettings::default().search();
    assert_eq!(
        settings.profile,
        occluview_align::SearchProfile::Standard,
        "Best fit must be allowed to search; local_only removes the global seed \
         and the radius ladder, which is what made it stop finding a scan that \
         was more than a couple of millimetres out"
    );
    let inverted = AlignSettings {
        orientation: Orientation::Inverted,
        ..AlignSettings::default()
    }
    .search();
    assert_eq!(
        inverted.normal_policy,
        occluview_align::NormalPolicy::Opposed
    );
    assert_eq!(inverted.profile, occluview_align::SearchProfile::Standard);
}
