//! Deviation map measurement tests.

use occluview_geometry::surface::{CancelFlag, Soup, SurfaceIndex};

use super::super::test_support::{lifted, many_positions, map_of, settings, sheet};
use super::super::{
    DeviationMap, DeviationSettings, NO_DATA_COLOR, Orientation, RampSettings, Validity, deviation,
    deviation_colors, deviation_stats,
};
use crate::{EXCLUDED, INCLUDED, Rigid};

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
    assert!(
        map.signed_mm
            .iter()
            .all(|value| (*value + 0.25).abs() < 1e-4)
    );
}

#[test]
fn inverted_orientation_flips_every_sign() {
    let (positions, indices) = sheet();
    let inverted = DeviationSettings {
        orientation: Orientation::Inverted,
        ..settings()
    };
    let map = map_of(&lifted(&positions, 0.4), &indices, &inverted);
    assert!(
        map.signed_mm
            .iter()
            .all(|value| (*value + 0.4).abs() < 1e-4)
    );
}

#[test]
fn ignored_orientation_reports_magnitude_only() {
    let (positions, indices) = sheet();
    let ignored = DeviationSettings {
        orientation: Orientation::Ignored,
        ..settings()
    };
    let map = map_of(&lifted(&positions, -0.3), &indices, &ignored);
    assert!(
        map.signed_mm
            .iter()
            .all(|value| (*value - 0.3).abs() < 1e-4)
    );
}

#[test]
fn vertices_beyond_the_radius_are_out_of_reach_and_grey() {
    let (positions, indices) = sheet();
    let map = map_of(&lifted(&positions, 50.0), &indices, &settings());
    assert!(
        map.validity
            .iter()
            .all(|state| *state == Validity::OutOfReach)
    );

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

/// A moving shell with one near side just above a fixed grid and one far side out of reach.
fn deviation_map_with_near_and_far_sides() -> DeviationMap {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for x in 0..=8u8 {
        for y in 0..=8u8 {
            positions.extend([f32::from(x), f32::from(y), 0.]);
        }
    }
    for x in 0..8u32 {
        for y in 0..8u32 {
            let a = x * 9 + y;
            indices.extend([a, a + 9, a + 1, a + 1, a + 9, a + 10]);
        }
    }
    let fixed = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .unwrap();
    let mut shell_positions = positions.clone();
    for p in shell_positions.as_chunks_mut::<3>().0 {
        p[2] = 0.2;
    }
    for p in positions.as_chunks::<3>().0 {
        shell_positions.extend([p[0], p[1], 5.]);
    }
    let mut shell_indices = indices.clone();
    for t in indices.as_chunks::<3>().0 {
        shell_indices.extend([t[0] + 81, t[2] + 81, t[1] + 81]);
    }
    let shell = Soup {
        positions: &shell_positions,
        indices: &shell_indices,
        mask: None,
    };
    deviation(
        shell,
        &fixed,
        Rigid::IDENTITY,
        &DeviationSettings {
            orientation: Orientation::Ignored,
            ..DeviationSettings::default()
        },
        &CancelFlag::new(),
    )
}

#[test]
fn partial_fit_keeps_measurement_grey() {
    let moving = Soup {
        positions: &[0., 0., 0., 1., 0., 0., 0., 1., 0., 50., 50., 50.],
        indices: &[0, 1, 2],
        mask: None,
    };
    let fixed = SurfaceIndex::build(Soup {
        positions: &[0., 0., 0., 1., 0., 0., 0., 1., 0.],
        indices: &[0, 1, 2],
        mask: None,
    })
    .unwrap();
    let map = deviation(
        moving,
        &fixed,
        Rigid::IDENTITY,
        &DeviationSettings::default(),
        &CancelFlag::new(),
    );
    let stats = deviation_stats(&map, 0.1);
    assert_ne!(map.validity[3], Validity::Measured);
    assert!(stats.summary.is_none());
    let colors = deviation_colors(&map, &RampSettings::default());
    assert_eq!(colors[3], NO_DATA_COLOR);
    let map = deviation_map_with_near_and_far_sides();
    let stats = deviation_stats(&map, 0.1);
    assert_eq!(stats.measured, 81);
    assert_eq!(stats.unmeasured.out_of_reach, 81);
    assert_eq!(stats.measured + stats.unmeasured.total(), 162);
    assert!((stats.summary.unwrap().rms - 0.2).abs() < 1e-6);
    assert_eq!(stats.summary.unwrap().within_tolerance, 0.);
    let colors = deviation_colors(&map, &RampSettings::default());
    assert!(colors[81..].iter().all(|c| *c == NO_DATA_COLOR));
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
    let mask = [
        crate::INCLUDED,
        crate::EXCLUDED,
        crate::INCLUDED,
        crate::INCLUDED,
    ];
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
    assert!(
        map.validity
            .iter()
            .all(|state| *state == Validity::NonFinite)
    );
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

    assert!(
        map.validity
            .iter()
            .all(|state| *state == Validity::OutOfReach)
    );
}

#[test]
fn a_non_positive_or_non_finite_influence_radius_measures_nothing() {
    let (positions, indices) = sheet();
    for radius in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let map = map_of(
            &positions,
            &indices,
            &DeviationSettings {
                influence_radius_mm: radius,
                ..settings()
            },
        );
        assert!(
            map.validity
                .iter()
                .all(|state| *state == Validity::OutOfReach),
            "radius {radius} must measure no vertex"
        );
    }
}

#[test]
fn a_non_finite_pose_reports_every_vertex_non_finite() {
    let (positions, indices) = sheet();
    let index = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .unwrap();
    let map = deviation(
        Soup {
            positions: &positions,
            indices: &indices,
            mask: None,
        },
        &index,
        Rigid::new(glam::DQuat::IDENTITY, glam::DVec3::new(f64::NAN, 0., 0.)),
        &settings(),
        &CancelFlag::new(),
    );
    assert!(
        map.validity
            .iter()
            .all(|state| *state == Validity::NonFinite)
    );
    assert!(map.signed_mm.iter().all(|value| *value == 0.));
}

#[test]
fn twins_of_a_point_share_one_answer_and_an_excluded_twin_keeps_its_own() {
    let positions = [0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 4.0, 0.0];
    let fixed = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &[0, 1, 2],
        mask: None,
    })
    .unwrap();
    // The same point named three times, the first of them excluded.
    let moving = [1.0, 1.0, 0.1, 1.0, 1.0, 0.1, 1.0, 1.0, 0.1];
    let map = deviation(
        Soup {
            positions: &moving,
            indices: &[0, 1, 2],
            mask: Some(&[EXCLUDED, INCLUDED, INCLUDED]),
        },
        &fixed,
        Rigid::IDENTITY,
        &DeviationSettings::default(),
        &CancelFlag::new(),
    );
    assert_eq!(map.validity[0], Validity::Excluded);
    assert_eq!(map.validity[1], Validity::Measured);
    assert_eq!(map.validity[2], Validity::Measured);
    assert_eq!(map.signed_mm[0].to_bits(), 0.0_f32.to_bits());
    assert_eq!(map.signed_mm[1].to_bits(), map.signed_mm[2].to_bits());
    assert!((map.signed_mm[1] - 0.1).abs() < 1e-6);
}
