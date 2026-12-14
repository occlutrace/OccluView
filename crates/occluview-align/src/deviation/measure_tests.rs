//! Deviation map measurement tests.
#![allow(clippy::expect_used)]

use super::test_support::{lifted, many_positions, map_of, settings, sheet};
use super::{
    deviation, deviation_colors, deviation_stats, DeviationSettings, RampSettings, Validity,
    NO_DATA_COLOR,
};
use crate::{CancelFlag, Orientation, Rigid, Soup, SurfaceIndex};

#[test]
fn a_surface_above_the_target_reads_positive() {
    let (positions, indices) = sheet();
    let map = map_of(&lifted(&positions, 0.4), &indices, &settings());
    for (value, state) in map.signed_mm.iter().zip(&map.validity) {
        assert_eq!(*state, Validity::Measured);
        assert!((*value - 0.4).abs() < 1e-4, "expected +0.4, got {value}");
    }
}

#[test]
fn a_surface_below_the_target_reads_negative() {
    let (positions, indices) = sheet();
    let map = map_of(&lifted(&positions, -0.25), &indices, &settings());
    assert!(map
        .signed_mm
        .iter()
        .all(|value| (*value + 0.25).abs() < 1e-4));
}

#[test]
fn inverted_orientation_flips_every_sign() {
    let (positions, indices) = sheet();
    let inverted = DeviationSettings {
        orientation: Orientation::Inverted,
        ..settings()
    };
    let map = map_of(&lifted(&positions, 0.4), &indices, &inverted);
    assert!(map
        .signed_mm
        .iter()
        .all(|value| (*value + 0.4).abs() < 1e-4));
}

#[test]
fn ignored_orientation_reports_magnitude_only() {
    let (positions, indices) = sheet();
    let ignored = DeviationSettings {
        orientation: Orientation::Ignored,
        ..settings()
    };
    let map = map_of(&lifted(&positions, -0.3), &indices, &ignored);
    assert!(map
        .signed_mm
        .iter()
        .all(|value| (*value - 0.3).abs() < 1e-4));
}

#[test]
fn vertices_beyond_the_radius_are_out_of_reach_and_grey() {
    let (positions, indices) = sheet();
    let map = map_of(&lifted(&positions, 50.0), &indices, &settings());
    assert!(map
        .validity
        .iter()
        .all(|state| *state == Validity::OutOfReach));

    let stats = deviation_stats(&map, 0.2);
    assert_eq!(stats.measured, 0);
    assert_eq!(stats.unmeasured.total() as usize, map.validity.len());
    assert_eq!(
        stats.unmeasured.out_of_reach as usize,
        map.validity.len(),
        "out of reach is not the same answer as unusable data"
    );

    let colors = deviation_colors(&map, &RampSettings::default());
    assert!(colors.iter().all(|color| *color == NO_DATA_COLOR));
}

#[test]
fn a_painted_out_vertex_is_excluded_from_the_map_and_the_numbers() {
    let (fixed_positions, fixed_indices) = sheet();
    let index = SurfaceIndex::build(Soup {
        positions: &fixed_positions,
        indices: &fixed_indices,
        mask: None,
    })
    .unwrap();
    let moving = lifted(&fixed_positions, 0.1);
    let mask = [0u8, 1, 0, 0];
    let map = deviation(
        Soup {
            positions: &moving,
            indices: &fixed_indices,
            mask: Some(&mask),
        },
        &index,
        Rigid::IDENTITY,
        &settings(),
        &CancelFlag::new(),
    );

    assert_eq!(map.validity[1], Validity::Excluded);
    assert_eq!(map.validity[0], Validity::Measured);

    let stats = deviation_stats(&map, 0.2);
    assert_eq!(stats.measured, 3, "a painted vertex must leave the numbers");
    let colors = deviation_colors(&map, &RampSettings::default());
    assert_eq!(colors[1], NO_DATA_COLOR);
}

#[test]
fn a_non_finite_vertex_is_named_as_such() {
    let (positions, indices) = sheet();
    let mut moving = lifted(&positions, 0.1);
    moving[0] = f32::NAN;
    let map = map_of(&moving, &indices, &settings());
    assert_eq!(map.validity[0], Validity::NonFinite);
}

#[test]
fn a_distance_outside_the_map_precision_is_unusable() {
    let (fixed_positions, fixed_indices) = sheet();
    let index = SurfaceIndex::build(Soup {
        positions: &fixed_positions,
        indices: &fixed_indices,
        mask: None,
    })
    .unwrap();
    let moving = many_positions(32);
    let map = deviation(
        Soup {
            positions: &moving,
            indices: &[],
            mask: None,
        },
        &index,
        Rigid::new(glam::DQuat::IDENTITY, glam::DVec3::Z * 1e40),
        &DeviationSettings {
            influence_radius_mm: 2e40,
            ..settings()
        },
        &CancelFlag::new(),
    );
    assert!(map.signed_mm.iter().all(|value| value.is_finite()));
    assert!(map
        .validity
        .iter()
        .all(|state| *state == Validity::NonFinite));
    assert!(deviation_stats(&map, 0.1).summary.is_none());
}

#[test]
fn a_cancelled_run_marks_everything_unmeasured() {
    let (positions, indices) = sheet();
    let (fixed_positions, fixed_indices) = sheet();
    let index = SurfaceIndex::build(Soup {
        positions: &fixed_positions,
        indices: &fixed_indices,
        mask: None,
    })
    .unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();

    let map = deviation(
        Soup {
            positions: &positions,
            indices: &indices,
            mask: None,
        },
        &index,
        Rigid::IDENTITY,
        &settings(),
        &cancel,
    );

    assert!(map
        .validity
        .iter()
        .all(|state| *state == Validity::OutOfReach));
}
