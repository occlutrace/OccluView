use super::{legend_bounds, legend_color_at, legend_value_mm, NumberFormat, LEGEND_STEPS};
use occluview_align::{ramp_color, RampMode, RampSettings};

#[test]
fn legend_labels_preserve_the_range_controls_micrometre_precision() {
    for (tag, expected) in [("en", "0.001"), ("de", "0,001")] {
        let (_, high) = legend_bounds(RampMode::Magnitude, 0.001, NumberFormat::for_tag(tag));
        assert_eq!(high, format!("≥ {expected} mm"));
    }
}

fn ramp(mode: RampMode, scale_mm: f64) -> RampSettings {
    RampSettings {
        min_mm: 0.0,
        scale_mm,
        tolerance_mm: 0.2,
        bands: None,
        mode,
    }
}

#[test]
fn configured_legend_limits_match_the_colors_painted_on_the_scan() {
    let ramp = RampSettings {
        min_mm: 0.02,
        scale_mm: 0.10,
        ..ramp(RampMode::Magnitude, 0.10)
    };
    assert_eq!(
        legend_color_at(0, LEGEND_STEPS, &ramp),
        ramp_color(0.02, &ramp)
    );
    assert_eq!(
        legend_color_at(LEGEND_STEPS - 1, LEGEND_STEPS, &ramp),
        ramp_color(0.10, &ramp)
    );
    assert_eq!(ramp_color(0.0, &ramp), ramp_color(0.02, &ramp));
}

fn bar(mode: RampMode, scale_mm: f64) -> Vec<[u8; 4]> {
    let ramp = ramp(mode, scale_mm);
    (0..LEGEND_STEPS)
        .map(|step| legend_color_at(step, LEGEND_STEPS, &ramp))
        .collect()
}

/// A zero maximum shows one cold stop and a hot remainder.
#[test]
fn a_zero_maximum_legend_still_shows_its_hot_side() {
    let bar = bar(RampMode::Magnitude, 0.0);
    let cold = ramp_color(0.0, &ramp(RampMode::Magnitude, 0.0));
    let hot = ramp_color(0.05, &ramp(RampMode::Magnitude, 0.0));
    assert_ne!(cold, hot, "the fixture needs two distinct stops");

    assert_eq!(
        bar[0], cold,
        "exact zero has to stay the cold stop at a zero maximum"
    );
    assert!(
        bar[1..].iter().all(|swatch| *swatch == hot),
        "every non-zero deviation is past a zero maximum and must read hot"
    );
    assert_eq!(
        legend_bounds(RampMode::Magnitude, 0.0, NumberFormat::for_tag("en")),
        ("0.000 mm".to_owned(), "> 0.000 mm".to_owned()),
        "the open end has to be labelled as such"
    );
}

/// The signed ramp has the same zero-maximum state, and it needs the input
/// the mapping would receive: the nominal stop at exact zero and the two
/// saturated sides for the signed ends. A magnitude-only special case would
/// leave it a solid nominal green bar under a red/blue surface.
#[test]
fn a_zero_maximum_signed_legend_still_spans_both_sides() {
    let signed = ramp(RampMode::Signed, 0.0);
    let bar = bar(RampMode::Signed, 0.0);
    let cold = ramp_color(f64::NEG_INFINITY, &signed);
    let nominal = ramp_color(0.0, &signed);
    let hot = ramp_color(f64::INFINITY, &signed);

    assert_ne!(cold, nominal, "the fixture needs a cold side");
    assert_ne!(nominal, hot, "the fixture needs a hot side");
    assert_eq!(bar[0], cold, "the bar must start cold");
    assert_eq!(
        bar[LEGEND_STEPS / 2],
        nominal,
        "exact zero keeps its nominal stop in the middle"
    );
    assert_eq!(bar[LEGEND_STEPS - 1], hot, "the bar must end hot");
}

/// The swatch nearest a measured value carries that value's colour.
#[test]
fn every_legend_swatch_carries_the_colour_of_the_value_it_stands_for() {
    for scale_mm in [0.01, 0.05, 0.10] {
        let ramp = ramp(RampMode::Magnitude, scale_mm);
        for value_mm in [0.0, 0.005, 0.02, 0.08] {
            let painted = ramp_color(value_mm, &ramp);
            let mut nearest = (f64::INFINITY, painted);
            for step in 0..LEGEND_STEPS {
                let at = legend_value_mm(step, LEGEND_STEPS, ramp.mode, ramp.scale_mm);
                let distance = (at - value_mm).abs();
                if distance < nearest.0 {
                    nearest = (distance, legend_color_at(step, LEGEND_STEPS, &ramp));
                }
            }
            let (distance, nearest) = nearest;
            assert!(
                distance.is_finite(),
                "a distance is needed to report a mismatch"
            );
            for channel in 0..3 {
                let surface = i32::from(painted[channel]);
                let bar = i32::from(nearest[channel]);
                assert!(
                    (surface - bar).abs() <= 24,
                    "at scale {scale_mm} the bar shows {nearest:?} for a surface reading \
                     {painted:?} at {value_mm} mm"
                );
            }
        }
    }
}

/// The magnitude bar must sweep its non-negative domain. A negative half
/// would mirror the absolute ramp, put zero in the middle, and label a
/// distance that cannot be negative.
#[test]
fn the_magnitude_legend_runs_cold_to_hot_and_never_mirrors() {
    let bar = bar(RampMode::Magnitude, 0.5);
    let first = bar[0];
    let last = bar[bar.len() - 1];
    assert!(
        first[2] > 180 && first[0] < 90,
        "the bar must start at the cold end, got {first:?}"
    );
    assert!(
        last[0] > 200 && last[2] < 60,
        "the bar must end at the hot end, got {last:?}"
    );
    assert_ne!(
        first, last,
        "a mirrored bar has the same colour at both ends"
    );
    // The stops are softened, so red and blue are not strictly monotonic
    // along the bar. Adjacent swatches must still step smoothly: a
    // mirrored or mis-ordered bar shows up as a hard jump between them.
    for pair in bar.windows(2) {
        let largest_jump = (0..3)
            .map(|channel| i16::from(pair[1][channel]).abs_diff(i16::from(pair[0][channel])))
            .max()
            .unwrap_or(0);
        assert!(
            largest_jump <= 12,
            "the bar jumps {largest_jump} levels: {:?} then {:?}",
            pair[0],
            pair[1]
        );
    }
}

/// The signed ramp has two sides, and its bar must still show
/// both: blue below, green at nominal, red above.
#[test]
fn the_signed_legend_still_spans_both_sides() {
    let bar = bar(RampMode::Signed, 0.5);
    let first = bar[0];
    let middle = bar[bar.len() / 2];
    let last = bar[bar.len() - 1];
    assert!(first[2] > first[0], "the cold end must be blue: {first:?}");
    assert!(
        middle[1] > middle[0] && middle[1] > middle[2],
        "nominal must sit in the middle: {middle:?}"
    );
    assert!(last[0] > last[2], "the hot end must be red: {last:?}");
}

#[test]
fn the_bounds_name_the_scale_the_bar_was_drawn_over() {
    assert_eq!(
        legend_bounds(RampMode::Magnitude, 0.5, NumberFormat::for_tag("en")),
        ("0.000 mm".to_owned(), "≥ 0.500 mm".to_owned()),
        "a magnitude bar starts at nothing, never at a negative distance"
    );
    assert_eq!(
        legend_bounds(RampMode::Signed, 0.5, NumberFormat::for_tag("en")),
        ("−0.500 mm".to_owned(), "+0.500 mm".to_owned())
    );
}
