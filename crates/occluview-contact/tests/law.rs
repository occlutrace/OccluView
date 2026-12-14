//! The color laws: stops, gate, feather and slider.

#![allow(clippy::float_cmp)]

use occluview_contact::{
    ContactScale, CLINICAL, FIELD_FAR_SENTINEL_MM, LOAD_MAX_MM, LOAD_MIN_MM, SEARCH_RADIUS_MM,
    TIGHTNESS,
};

#[test]
fn every_stop_inside_the_gate_reads_the_colour_it_was_written_with() {
    for law in [&TIGHTNESS, &CLINICAL] {
        let scale = ContactScale::new(law, law.load_mm);
        for (index, (mm, srgb)) in law.stops.iter().enumerate() {
            let colour = scale.color_at(*mm);
            if *mm >= law.paint_far_mm {
                assert_eq!(
                    colour[3], 0,
                    "the far edge is where the paint has already reached nothing: {mm} mm"
                );
                continue;
            }
            assert_eq!(
                [colour[0], colour[1], colour[2]],
                *srgb,
                "{} stop {index} at {mm} mm reads {colour:?}, not {srgb:?}",
                law.id
            );
            assert_eq!(colour[3], 255, "an inside stop is fully opaque: {mm} mm");
        }
    }
}

#[test]
fn the_far_feather_runs_between_solid_and_nothing() {
    let scale = ContactScale::new(&CLINICAL, CLINICAL.load_mm);
    assert_eq!(scale.paint_weight_at(CLINICAL.paint_far_mm), 0.0);
    assert_eq!(
        scale.paint_weight_at(CLINICAL.paint_far_mm - CLINICAL.far_fade_mm),
        1.0
    );
    assert!(
        (scale.paint_weight_at(CLINICAL.paint_far_mm - CLINICAL.far_fade_mm / 2.0) - 0.5).abs()
            < 1e-9,
        "the feather is a smoothstep, so its midpoint is half opaque"
    );
    assert_eq!(scale.paint_weight_at(CLINICAL.paint_far_mm + 0.001), 0.0);
    assert_eq!(scale.paint_weight_at(f64::NAN), 0.0);
    assert_eq!(scale.paint_weight_at(f64::INFINITY), 0.0);
}

#[test]
fn the_gate_and_the_paint_agree_on_what_is_shown() {
    for (law, load) in [(&TIGHTNESS, TIGHTNESS.load_mm), (&CLINICAL, 0.2)] {
        let scale = ContactScale::new(law, load);
        let far = law.paint_far_mm;
        let deepest = scale.stop_mm(law.stops.len() - 1);
        let steps = 400;
        for step in 0..=steps {
            let value = far - (f64::from(step) / f64::from(steps)) * (far - deepest);
            // Paint must stay a subset of the gate.
            if scale.color_at(value)[3] > 0 {
                assert!(
                    scale.is_painted(value),
                    "{} painted {value} mm without covering it",
                    law.id
                );
            }
        }
        assert_eq!(scale.color_at(far - law.far_fade_mm)[3], 255);
        assert!(scale.color_at(far - law.far_fade_mm / 2.0)[3] > 0);
        // The far edge is covered but invisible.
        assert!(scale.is_painted(far));
        assert_eq!(scale.color_at(far), [0, 0, 0, 0]);
        assert_eq!(scale.color_at(far + 0.01), [0, 0, 0, 0]);
        assert!(!scale.is_painted(far + 0.01));
        assert!(!scale.is_painted(f64::NAN));
        assert!(!scale.is_painted(f64::NEG_INFINITY));
    }
}

#[test]
fn the_bite_warms_from_the_touch_line_to_the_red_stop() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    assert!(
        warmth(scale.color_at(0.0)) < 0,
        "the lightest contact there is must read cool, not warm"
    );
    assert!(
        warmth(scale.color_at(-TIGHTNESS.load_mm)) > 0,
        "the load depth is where red has arrived"
    );

    // Oklab mixing is not monotone in this scalar: warmth can dip a few units between stops.
    let mut previous: Option<i32> = None;
    for (mm, _) in TIGHTNESS.stops {
        if *mm > 0.0 || *mm < -TIGHTNESS.load_mm {
            continue;
        }
        let here = warmth(scale.color_at(*mm));
        if let Some(earlier) = previous {
            assert!(
                here >= earlier - 12,
                "warmth fell away between stops at {mm} mm: {here} after {earlier}"
            );
        }
        previous = Some(here);
    }
}

#[test]
fn the_paint_leaves_by_opacity_and_never_by_turning_pale() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    let touch = scale.color_at(0.0);
    let mut previous = 255_u8;
    for step in 0..=10 {
        let gap = f64::from(step) * (TIGHTNESS.paint_far_mm / 10.0);
        let faded = scale.color_at(gap);
        if faded[3] == 0 {
            continue;
        }
        assert_eq!(
            [faded[0], faded[1], faded[2]],
            [touch[0], touch[1], touch[2]],
            "the tolerance drifted in hue at {gap} mm instead of only in alpha"
        );
        assert!(
            faded[3] <= previous,
            "the feather is not monotonic at {gap} mm"
        );
        previous = faded[3];
    }
    assert!(previous < 255, "the feather never actually faded");
}

#[test]
fn articulating_paper_leaves_the_rest_of_the_tooth_bare() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    assert_eq!(scale.color_at(0.05)[3], 0, "a 50 um gap is not a contact");
    assert_eq!(scale.color_at(0.2)[3], 0, "a 200 um gap is not a contact");
    assert_eq!(scale.color_at(1.0)[3], 0, "a 1 mm gap is certainly not");
    assert_eq!(
        scale.color_at(f64::NAN)[3],
        0,
        "a vertex that found no opposing surface is not painted, or guessed at"
    );
    assert_eq!(scale.color_at(0.0)[3], 255, "the touch line is a contact");
    assert_eq!(
        scale.color_at(-0.1)[3],
        255,
        "and so is 100 um into the bite"
    );
}

#[test]
fn the_slider_scales_penetration_stops_only() {
    for law in [&TIGHTNESS, &CLINICAL] {
        let base = ContactScale::new(law, law.load_mm);
        let wide = ContactScale::new(law, LOAD_MAX_MM);
        assert_eq!(base.load_mm(), law.load_mm);
        assert_eq!(wide.load_mm(), LOAD_MAX_MM);

        for index in 0..law.stops.len() {
            let (mm, _) = law.stops[index];
            if mm >= 0.0 {
                assert_eq!(
                    base.stop_mm(index),
                    wide.stop_mm(index),
                    "{}: the gap side moved with the slider at {mm} mm",
                    law.id
                );
                assert_eq!(
                    base.color_at(mm),
                    wide.color_at(mm),
                    "{}: the gap colour moved with the slider at {mm} mm",
                    law.id
                );
            } else {
                // Penetration stops scale until the SEARCH_RADIUS_MM stop cap, then clamp.
                let scaled = mm * (LOAD_MAX_MM / law.load_mm);
                let expected = scaled.max(-SEARCH_RADIUS_MM);
                assert!(
                    (wide.stop_mm(index) - expected).abs() < 1e-9,
                    "{}: penetration stop {index} is {}, expected {expected}",
                    law.id,
                    wide.stop_mm(index)
                );
                assert!(
                    wide.stop_mm(index) <= base.stop_mm(index) + 1e-9,
                    "{}: the slider must not make a stop shallower",
                    law.id
                );
            }
        }
        assert_eq!(base.color_at(0.0), wide.color_at(0.0));
    }
}

#[test]
fn the_load_depth_is_clamped_to_the_slider_range() {
    let law = &TIGHTNESS;
    assert_eq!(
        ContactScale::new(law, 0.001).load_mm(),
        LOAD_MIN_MM,
        "below the narrowest useful depth the ramp would report the scanner"
    );
    assert_eq!(ContactScale::new(law, 5.0).load_mm(), LOAD_MAX_MM);
    assert_eq!(
        ContactScale::new(law, f64::NAN).load_mm(),
        law.load_mm,
        "a non-finite request falls back to the law's own depth, not to a clamp of NaN"
    );
    assert_eq!(ContactScale::new(law, f64::INFINITY).load_mm(), law.load_mm);
}

#[test]
fn warmth_drops_by_at_most_twelve_per_hundredth_millimeter() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    let mut previous: Option<i32> = None;
    for step in 0..=200 {
        let value = -(f64::from(step) / 100.0);
        let here = warmth(scale.color_at(value));
        if let Some(earlier) = previous {
            assert!(
                here >= earlier - 12,
                "warmth dropped by more than 12 at {value} mm: {here} after {earlier}"
            );
        }
        previous = Some(here);
    }
}

/// Redness measured against the strongest rival channel.
fn warmth(colour: [u8; 4]) -> i32 {
    i32::from(colour[0]) - i32::from(colour[1]).max(i32::from(colour[2]))
}

#[test]
fn no_ramp_stop_is_deeper_than_the_probe_can_reach() {
    for law in [&TIGHTNESS, &CLINICAL] {
        for load in [
            law.load_mm,
            f64::midpoint(law.load_mm, LOAD_MAX_MM),
            LOAD_MAX_MM,
        ] {
            let scale = ContactScale::new(law, load);
            // Scaled penetration stops cap at -SEARCH_RADIUS_MM; a larger
            // search radius setting does not move the cap.
            for index in 0..law.stops.len() {
                let stop = scale.stop_mm(index);
                assert!(
                    stop >= -SEARCH_RADIUS_MM,
                    "stop {index} at load {load} is {stop} mm, past the {SEARCH_RADIUS_MM} mm reach"
                );
            }
        }
    }
}

/// An index past the last stop clamps to the deepest stop position.
#[test]
fn an_out_of_range_stop_reads_zero() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    let deepest = scale.stop_mm(TIGHTNESS.stops.len() - 1);
    assert_eq!(scale.stop_mm(TIGHTNESS.stops.len()), deepest);
    assert_eq!(scale.stop_mm(usize::MAX), deepest);
}

#[test]
fn the_far_sentinel_is_outside_every_paint_gate() {
    let sentinel = f64::from(FIELD_FAR_SENTINEL_MM);
    for law in [&TIGHTNESS, &CLINICAL] {
        let scale = ContactScale::new(law, law.load_mm);
        assert!(
            sentinel > law.paint_far_mm,
            "{}: the far sentinel {sentinel} mm is inside its paint gate {} mm",
            law.id,
            law.paint_far_mm
        );
        assert!(
            !scale.is_painted(sentinel),
            "{}: the far sentinel is inside the paint gate",
            law.id
        );
    }
}
