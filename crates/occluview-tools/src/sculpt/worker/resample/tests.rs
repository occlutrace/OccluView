//! Tests that the dabs of a path do not depend on how the path was cut into samples.
#![allow(
    clippy::cast_precision_loss,
    reason = "Test coordinates are made from small counts."
)]

use super::*;
use crate::sculpt::kernel::BrushMode;
use crate::sculpt::tool::SculptTip;

fn sample(x: f32, at_ms: f64) -> BrushRayStep {
    BrushRayStep {
        origin: [x, 0.0, 5.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 10.0,
        clip_plane: None,
        radius_mm: 1.0,
        strength: 0.5,
        mode: BrushMode::Add,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
        at_ms,
    }
}

fn dabs_of(samples: &[BrushRayStep]) -> Vec<Dab> {
    let mut path = StrokeResampler::default();
    let mut dabs = Vec::new();
    path.begin();
    for sample in samples {
        path.push(sample, &mut dabs);
    }
    path.flush(&mut dabs);
    dabs
}

/// The path from 0 to `length` millimeters over `ms`, reported `reports` times.
fn motion(length: f32, ms: f64, reports: u32) -> Vec<BrushRayStep> {
    (0..=reports)
        .map(|report| {
            let part = f64::from(report) / f64::from(reports);
            sample(length * part as f32, ms * part)
        })
        .collect()
}

#[test]
fn a_fast_motion_is_dabbed_every_half_radius_however_rarely_it_is_reported() {
    for reports in [1, 3, 40] {
        let dabs = dabs_of(&motion(10.0, 160.0, reports));
        assert_eq!(dabs.len(), 21, "{reports} reports");
        for (index, dab) in dabs.iter().enumerate().skip(1) {
            let at = index as f32 * 0.5;
            assert!(
                (dab.step.origin[0] - at).abs() < 1e-3,
                "{reports} reports: dab {index} at {}",
                dab.step.origin[0]
            );
            assert!((dab.elapsed_ms - 8.0).abs() < 1e-3, "{reports} reports");
        }
    }
}

#[test]
fn a_slow_motion_is_dabbed_by_its_time_and_dosed_once() {
    for reports in [4, 50] {
        let dabs = dabs_of(&motion(0.4, 440.0, reports));
        let dosed: f64 = dabs.iter().skip(1).map(|dab| dab.elapsed_ms).sum();
        assert!((dosed - 440.0).abs() < 1e-3, "{reports} reports: {dosed}");
        // 44 ms for a radius of 1 mm.
        assert_eq!(dabs.len(), 11, "{reports} reports");
    }
}

#[test]
fn a_held_pointer_is_dabbed_by_its_time_however_often_it_is_reported() {
    for reports in [2, 10, 33] {
        let mut samples = motion(0.0, 440.0, reports);
        for held in samples.iter_mut().skip(1) {
            held.hold = true;
        }
        let dabs = dabs_of(&samples);
        let dosed: f64 = dabs.iter().skip(1).map(|dab| dab.elapsed_ms).sum();
        assert!((dosed - 440.0).abs() < 1e-3, "{reports} reports: {dosed}");
        assert_eq!(dabs.len(), 11, "{reports} reports");
    }
}

#[test]
fn a_changed_brush_and_a_pause_each_dab_their_own_sample() {
    let mut removing = sample(0.2, 60.0);
    removing.mode = BrushMode::Remove;
    let paused = sample(0.3, 60.0 + GAP_MS + 1.0);
    let dabs = dabs_of(&[sample(0.0, 0.0), sample(0.1, 40.0), removing, paused]);
    let seen: Vec<(f32, f64, BrushMode)> = dabs
        .iter()
        .map(|dab| (dab.step.origin[0], dab.elapsed_ms, dab.step.mode))
        .collect();
    assert_eq!(
        seen,
        vec![
            (0.0, DWELL_FULL_DOSE_MS, BrushMode::Add),
            // What no dab had reached is closed before the brush changes.
            (0.1, 40.0, BrushMode::Add),
            (0.2, 20.0, BrushMode::Remove),
            (0.3, DWELL_FULL_DOSE_MS, BrushMode::Add),
        ]
    );
}

#[test]
fn the_first_dab_takes_the_full_window_and_later_strokes_are_dosed_by_the_time_between() {
    let mut path = StrokeResampler::default();
    let mut dabs = Vec::new();
    for (at_ms, stroke_start) in [(0.0, true), (30.0, true), (80.0, true), (500.0, true)] {
        if stroke_start {
            path.begin();
        }
        path.push(&sample(0.0, at_ms), &mut dabs);
    }
    let doses: Vec<f64> = dabs.iter().map(|dab| dab.elapsed_ms).collect();
    assert_eq!(
        doses,
        vec![DWELL_FULL_DOSE_MS, 30.0, 50.0, DWELL_FULL_DOSE_MS]
    );
}
