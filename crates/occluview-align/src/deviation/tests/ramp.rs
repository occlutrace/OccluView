//! Deviation color ramp tests.

use super::super::ramp::MAGNITUDE_RAMP;
use super::super::test_support::{HOT_RGBA, ZERO_RGBA, all_measured};
use super::super::{
    DeviationMap, DeviationStats, DeviationSummary, MIN_MEASURED, NO_DATA_COLOR, RampMode,
    RampSettings, Unmeasured, Validity, deviation_colors, deviation_stats, ramp_color,
    suggested_scale_mm,
};

#[test]
fn signed_bands_use_the_same_distance_intervals_on_both_sides_of_zero() {
    let ramp = RampSettings {
        scale_mm: 1.0,
        bands: Some(4),
        mode: RampMode::Signed,
        ..RampSettings::default()
    };
    let zero = ramp_color(0.0, &ramp);
    for value in [-0.24, -0.01, 0.01, 0.24] {
        assert_eq!(ramp_color(value, &ramp), zero, "inside zero band: {value}");
    }
    for sign in [-1.0, 1.0] {
        assert_eq!(
            ramp_color(sign * 0.26, &ramp),
            ramp_color(sign * 0.49, &ramp)
        );
        assert_ne!(ramp_color(sign * 0.26, &ramp), zero);
    }
    let continuous = RampSettings {
        bands: None,
        ..ramp
    };
    for value in [-1.0, 1.0] {
        assert_eq!(ramp_color(value, &ramp), ramp_color(value, &continuous));
    }
}

#[test]
fn the_magnitude_ramp_is_blue_at_nothing_and_hot_at_the_scale() {
    let map = DeviationMap {
        signed_mm: vec![0.0, 0.5, -0.5],
        validity: vec![Validity::Measured; 3],
    };
    let colors = deviation_colors(
        &map,
        &RampSettings {
            mode: RampMode::Magnitude,
            ..RampSettings::default()
        },
    );
    assert!(
        colors[0][2] > colors[0][0] && colors[0][2] > colors[0][1],
        "no deviation must read blue"
    );
    assert!(colors[1][0] > colors[1][2], "full scale must read hot");
    assert_eq!(
        colors[1], colors[2],
        "magnitude ignores which side the surface sits on"
    );
}

#[test]
fn the_magnitude_ramp_lands_on_the_hot_stop() {
    let settings = RampSettings::default();
    let color = ramp_color(settings.scale_mm, &settings);
    assert_eq!(color, HOT_RGBA);
    assert_ne!(color, ZERO_RGBA);
}

#[test]
fn the_working_ramp_is_continuous_from_zero_to_tenth_and_clamps_above_it() {
    let ramp = RampSettings {
        scale_mm: 0.10,
        tolerance_mm: 0.01,
        mode: RampMode::Magnitude,
        ..RampSettings::default()
    };
    let zero = ramp_color(0.0, &ramp);
    assert_eq!(zero, ZERO_RGBA);
    assert_ne!(
        ramp_color(0.005, &ramp),
        zero,
        "tolerance must not flatten nonzero measured deviations"
    );
    assert_eq!(
        ramp_color(0.10, &ramp),
        HOT_RGBA,
        "0.10 mm is the hot endpoint"
    );
    assert_eq!(
        ramp_color(0.101, &ramp),
        ramp_color(10.0, &ramp),
        "everything past the selected maximum must stay red"
    );
}

#[test]
fn a_display_minimum_keeps_subthreshold_differences_cool_and_the_ceiling_hot() {
    let ramp = RampSettings {
        min_mm: 0.02,
        scale_mm: 0.10,
        ..RampSettings::default()
    };
    assert_eq!(ramp_color(0.0, &ramp), ramp_color(0.02, &ramp));
    assert_ne!(ramp_color(0.06, &ramp), ramp_color(0.02, &ramp));
    assert_eq!(ramp_color(0.10, &ramp), HOT_RGBA);
    assert_eq!(ramp_color(-0.10, &ramp), ramp_color(0.10, &ramp));
}

#[test]
fn an_absolute_zero_range_keeps_zero_blue_and_marks_any_error_red() {
    let ramp = RampSettings {
        scale_mm: 0.0,
        tolerance_mm: 0.01,
        mode: RampMode::Magnitude,
        ..RampSettings::default()
    };
    assert_eq!(ramp_color(0.0, &ramp), ZERO_RGBA);
    assert_eq!(ramp_color(0.000_001, &ramp), HOT_RGBA);
    assert_eq!(ramp_color(-0.000_001, &ramp), HOT_RGBA);
}

#[test]
fn the_shared_ramp_defaults_to_absolute_deviation() {
    assert_eq!(RampSettings::default().mode, RampMode::Magnitude);
}

#[test]
fn zero_bands_keep_the_ramp_continuous() {
    let banded = RampSettings {
        bands: Some(0),
        ..RampSettings::default()
    };
    for value in [0.0, 0.02, 0.05, 0.10] {
        assert_eq!(
            ramp_color(value, &banded),
            ramp_color(value, &RampSettings::default()),
            "zero bands must leave the ramp continuous at {value} mm"
        );
    }
}

#[test]
fn a_non_finite_measured_value_is_painted_as_no_data() {
    let map = DeviationMap {
        signed_mm: vec![f32::NAN, f32::INFINITY],
        validity: vec![Validity::Measured; 2],
    };
    assert_eq!(
        deviation_colors(&map, &RampSettings::default()),
        vec![NO_DATA_COLOR; 2]
    );
}

#[test]
fn the_magnitude_ramp_walks_blue_cyan_green_yellow_red_across_the_scale() {
    let ramp = RampSettings {
        mode: RampMode::Magnitude,
        ..RampSettings::default()
    };
    let at = |position: f64| ramp_color(position * ramp.scale_mm, &ramp);

    // Stops are softened for shading, so check the walk, not exact hues.
    let (mut cyan, mut green, mut yellow, mut red) = (false, false, false, false);
    let mut previous = at(0.0);
    assert!(
        previous[2] > 180 && previous[0] < 90,
        "nothing measured must read blue, got {previous:?}"
    );
    for step in 1..=100 {
        let color = at(f64::from(step) / 100.0);
        // A channel jump would reveal a skipped or misordered stop.
        let largest_jump = (0..3)
            .map(|channel| i16::from(color[channel]).abs_diff(i16::from(previous[channel])))
            .max()
            .unwrap_or(0);
        assert!(
            largest_jump <= 8,
            "the ramp jumps {largest_jump} levels at step {step}: {previous:?} then {color:?}"
        );
        cyan |= color[0] < 90 && color[1] > 160 && color[2] > 160;
        green |= color[1] > 180 && color[0] < 120 && color[2] < 120;
        yellow |= color[0] > 200 && color[1] > 150 && color[2] < 100;
        red |= color[0] > 200 && color[1] < 90 && color[2] < 60;
        previous = color;
    }
    assert!(cyan, "the ramp never passed through cyan");
    assert!(green, "the ramp never passed through green");
    assert!(yellow, "the ramp never passed through yellow");
    assert!(red, "the ramp never reached red");
    let [hot_r, hot_g, hot_b] = MAGNITUDE_RAMP[MAGNITUDE_RAMP.len() - 1].1;
    assert_eq!(
        at(1.0),
        [hot_r, hot_g, hot_b, 255],
        "the display scale must land on the hot stop exactly"
    );
}

#[test]
fn the_signed_ramp_is_blue_below_and_red_above() {
    let map = DeviationMap {
        signed_mm: vec![-0.5, 0.0, 0.5],
        validity: vec![Validity::Measured; 3],
    };
    let colors = deviation_colors(
        &map,
        &RampSettings {
            mode: RampMode::Signed,
            ..RampSettings::default()
        },
    );
    assert!(colors[0][2] > colors[0][0], "the negative end must be blue");
    assert!(colors[2][0] > colors[2][2], "the positive end must be red");
    assert!(
        colors[1][1] > colors[1][0] && colors[1][1] > colors[1][2],
        "zero must be green"
    );
}

#[test]
fn banded_mode_quantizes_neighbouring_values_to_one_color() {
    // 0.05 mm bands: 0.30 and 0.315 share one band, the continuous ramp does not.
    let map = DeviationMap {
        signed_mm: vec![0.30, 0.315],
        validity: vec![Validity::Measured; 2],
    };
    let ramp = RampSettings {
        scale_mm: 0.5,
        bands: Some(10),
        ..RampSettings::default()
    };
    let colors = deviation_colors(&map, &ramp);
    assert_eq!(colors[0], colors[1], "one band must be one colour");

    let continuous = deviation_colors(
        &map,
        &RampSettings {
            scale_mm: 0.5,
            ..RampSettings::default()
        },
    );
    assert_ne!(
        continuous[0], continuous[1],
        "the continuous ramp must still separate them"
    );
}

#[test]
fn tolerance_changes_statistics_not_map_colour() {
    let narrow = RampSettings {
        scale_mm: 0.10,
        tolerance_mm: 0.005,
        ..RampSettings::default()
    };
    let wide = RampSettings {
        tolerance_mm: 0.20,
        ..narrow
    };
    for value in [0.0, 0.002, 0.01, 0.05, 0.10, 0.25] {
        assert_eq!(
            ramp_color(value, &narrow),
            ramp_color(value, &wide),
            "tolerance must not change the colour at {value} mm"
        );
    }
}

#[test]
fn a_tolerance_wider_than_the_range_still_leaves_a_ramp() {
    let ramp = RampSettings {
        min_mm: 0.0,
        scale_mm: 0.2,
        tolerance_mm: 5.0,
        bands: None,
        mode: RampMode::Magnitude,
    };
    assert_ne!(
        ramp_color(0.2, &ramp),
        ramp_color(0.0, &ramp),
        "the display range must still separate its own ends"
    );
}

#[test]
fn the_suggested_scale_follows_a_badly_aligned_pair_instead_of_capping() {
    let summary = DeviationSummary {
        within_tolerance: 0.19,
        mean_abs: 1.1,
        rms: 1.378,
        median: 0.4,
        p95: 3.24,
        max_abs: 6.0,
    };
    let rough = DeviationStats {
        measured: 100_000,
        unmeasured: Unmeasured {
            out_of_reach: 10_855,
            ..Unmeasured::default()
        },
        summary: Some(summary),
    };
    let scale = suggested_scale_mm(&rough);
    assert!(
        scale >= summary.p95,
        "a scale of {scale} mm saturates a p95 of {} mm",
        summary.p95
    );
}

#[test]
fn the_suggested_scale_reaches_measurements_above_its_last_predefined_step() {
    let mut stats = deviation_stats(&all_measured(MIN_MEASURED), 0.1);
    for p95 in [10.01, 12.34, 1_000.01, f64::from(f32::MAX)] {
        stats.summary.as_mut().unwrap().p95 = p95;
        let scale = suggested_scale_mm(&stats);
        assert!(
            scale.is_finite() && scale >= p95,
            "scale {scale} cannot display p95 {p95}"
        );
    }
}

#[test]
fn the_suggested_scale_falls_back_to_the_floor_without_a_usable_p95() {
    let empty = deviation_stats(&all_measured(0), 0.1);
    assert_eq!(suggested_scale_mm(&empty), 0.01);
    let mut infinite = deviation_stats(&all_measured(MIN_MEASURED), 0.1);
    infinite.summary.as_mut().unwrap().p95 = f64::INFINITY;
    assert_eq!(suggested_scale_mm(&infinite), 0.01);
}

#[test]
fn a_non_finite_value_clamps_to_the_hot_stop() {
    let ramp = RampSettings::default();
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(ramp_color(value, &ramp), HOT_RGBA, "value {value}");
    }
}

#[test]
fn a_non_finite_or_negative_scale_maps_nonzero_magnitudes_to_the_hot_stop() {
    for scale_mm in [-0.1, f64::NAN, f64::INFINITY] {
        let ramp = RampSettings {
            scale_mm,
            mode: RampMode::Magnitude,
            ..RampSettings::default()
        };
        assert_eq!(ramp_color(0.0, &ramp), ZERO_RGBA, "scale {scale_mm}");
        assert_eq!(ramp_color(0.001, &ramp), HOT_RGBA, "scale {scale_mm}");
        assert_eq!(ramp_color(-0.001, &ramp), HOT_RGBA, "scale {scale_mm}");
    }
}

#[test]
fn deviation_colors_keeps_one_color_per_signed_value_with_a_short_validity() {
    let map = DeviationMap {
        signed_mm: vec![0.05, 0.05],
        validity: vec![Validity::Measured],
    };
    let colors = deviation_colors(&map, &RampSettings::default());
    assert_eq!(colors.len(), 2);
    assert_eq!(colors[1], NO_DATA_COLOR);
}

#[test]
fn a_non_finite_display_minimum_reads_as_zero() {
    let nan_min = RampSettings {
        min_mm: f64::NAN,
        ..RampSettings::default()
    };
    for value in [0.0, 0.02, 0.05, 0.10] {
        assert_eq!(
            ramp_color(value, &nan_min),
            ramp_color(value, &RampSettings::default()),
            "NaN minimum must read as zero at {value} mm"
        );
    }
}

#[test]
fn tiny_positive_scale_reaches_the_hot_stop() {
    let ramp = RampSettings {
        min_mm: 0.0,
        scale_mm: 1.0e-18,
        mode: RampMode::Magnitude,
        ..RampSettings::default()
    };
    assert_eq!(
        ramp_color(ramp.scale_mm, &ramp),
        HOT_RGBA,
        "a magnitude reaching the positive finite display scale must reach the hot ramp end"
    );
}
