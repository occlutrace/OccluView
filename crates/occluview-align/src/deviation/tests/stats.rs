//! Deviation statistics tests.

use occluview_geometry::surface::Soup;

use super::super::test_support::{
    all_measured, lifted, many_positions, map_of, offset_profile_grid, settings,
};
use super::super::{
    DeviationMap, MIN_MEASURED, NO_DATA_COLOR, RampSettings, Unmeasured, Validity,
    deviation_colors, deviation_stats, deviation_stats_by_corner,
};
use crate::display_map;

#[test]
fn statistics_count_only_measured_vertices() {
    const COUNT: usize = 40;
    let mut moving = lifted(&many_positions(COUNT), 0.1);
    moving[2] = 40.0;
    let map = map_of(&moving, &[], &settings());

    let stats = deviation_stats(&map, 0.2);
    assert_eq!(stats.unmeasured.total(), 1);
    assert_eq!(stats.unmeasured.out_of_reach, 1);
    #[allow(clippy::cast_possible_truncation, reason = "COUNT is 40 and fits u32")]
    let expected_measured = COUNT as u32 - 1;
    assert_eq!(stats.measured, expected_measured);
    let summary = stats
        .summary
        .expect("39 measured vertices clears MIN_MEASURED");
    assert!((summary.within_tolerance - 1.0).abs() < 1e-9);
    assert!((summary.mean_abs - 0.1).abs() < 1e-4);
}

fn assert_planar_offsets(positions: &[f32], map: &DeviationMap, count: usize) {
    for (vertex, point) in positions.as_chunks::<3>().0.iter().take(count).enumerate() {
        assert_eq!(map.validity[vertex], Validity::Measured);
        let expected = if point[0] == 0.0 { 0.0 } else { 0.2 };
        assert!(
            (map.signed_mm[vertex] - expected).abs() < 1e-6,
            "x={} reads {}, expected the exact planar offset {expected}",
            point[0],
            map.signed_mm[vertex]
        );
    }
    assert_eq!(map.validity[count], Validity::OutOfReach);
}

#[test]
fn remeshing_sampling_density_changes_vertex_summary_not_raw_readings() {
    let (mut coarse_positions, coarse_indices) = offset_profile_grid(&[0.0, 5.0, 10.0]);
    let mut dense_x = vec![0.0];
    dense_x.extend((0_u16..=32).map(|step| 5.0 + f32::from(step) * (5.0 / 32.0)));
    let (mut dense_positions, dense_indices) = offset_profile_grid(&dense_x);

    coarse_positions.extend_from_slice(&[5.0, 5.0, 50.0]);
    dense_positions.extend_from_slice(&[5.0, 5.0, 50.0]);

    let coarse_map = map_of(&coarse_positions, &coarse_indices, &settings());
    let dense_map = map_of(&dense_positions, &dense_indices, &settings());
    let coarse_grid_vertices = coarse_positions.len() / 3 - 1;
    let dense_grid_vertices = dense_positions.len() / 3 - 1;
    for (positions, map, count) in [
        (&coarse_positions, &coarse_map, coarse_grid_vertices),
        (&dense_positions, &dense_map, dense_grid_vertices),
    ] {
        assert_planar_offsets(positions, map, count);
    }

    let raw_before_display = coarse_map.clone();
    let coarse_stats = deviation_stats(&coarse_map, 0.1);
    let dense_stats = deviation_stats(&dense_map, 0.1);
    assert_eq!(
        coarse_stats.measured,
        u32::try_from(coarse_grid_vertices).unwrap()
    );
    assert_eq!(
        dense_stats.measured,
        u32::try_from(dense_grid_vertices).unwrap()
    );
    assert_eq!(coarse_stats.unmeasured.out_of_reach, 1);
    assert_eq!(dense_stats.unmeasured.out_of_reach, 1);
    let coarse_summary = coarse_stats.summary.unwrap();
    let dense_summary = dense_stats.summary.unwrap();
    assert!(
        (coarse_summary.mean_abs - (0.2 * 2.0 / 3.0)).abs() < 1e-6,
        "three x columns with two elevated columns: {coarse_summary:?}"
    );
    assert!(
        (dense_summary.mean_abs - (0.2 * 33.0 / 34.0)).abs() < 1e-6,
        "34 x columns with 33 elevated columns: {dense_summary:?}"
    );
    assert!((coarse_summary.within_tolerance - (1.0 / 3.0)).abs() < 1e-9);
    assert!((dense_summary.within_tolerance - (1.0 / 34.0)).abs() < 1e-9);

    let shown = display_map(
        &coarse_map,
        Soup {
            positions: &coarse_positions,
            indices: &coarse_indices,
            mask: None,
        },
    );
    assert_eq!(
        coarse_map, raw_before_display,
        "display smoothing must copy"
    );
    assert!(
        coarse_map
            .signed_mm
            .iter()
            .zip(&shown.signed_mm)
            .zip(&coarse_map.validity)
            .any(|((&raw, &displayed), state)| {
                *state == Validity::Measured && (raw - displayed).abs() > 1e-6
            }),
        "the varying field must change in the display copy"
    );
    assert_eq!(shown.validity, coarse_map.validity);
    assert_eq!(shown.signed_mm.last(), coarse_map.signed_mm.last());
    assert_eq!(deviation_stats(&coarse_map, 0.1), coarse_stats);
    assert_eq!(
        deviation_colors(&shown, &RampSettings::default())
            .last()
            .copied(),
        Some(NO_DATA_COLOR),
        "the unmeasured vertex remains grey in the display copy"
    );
}

#[test]
fn non_finite_readings_are_excluded_from_statistics() {
    let mut map = all_measured(MIN_MEASURED);
    map.signed_mm
        .extend_from_slice(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]);
    map.validity.extend_from_slice(&[Validity::Measured; 3]);
    let stats = deviation_stats(&map, 0.1);
    assert_eq!(stats.measured, MIN_MEASURED);
    assert_eq!(stats.unmeasured.unusable, 3);
    let summary = stats.summary.unwrap();
    assert!((summary.mean_abs - 0.05).abs() < 1e-7);
    assert!((summary.rms - 0.05).abs() < 1e-7);
    assert!((summary.within_tolerance - 1.0).abs() < 1e-9);
}

#[test]
fn an_even_sized_map_uses_both_middle_values_for_its_median() {
    let mut map = all_measured(MIN_MEASURED);
    for (slot, value) in map.signed_mm.iter_mut().enumerate() {
        *value = if slot < map.validity.len() / 2 {
            -0.04
        } else {
            0.08
        };
    }
    let summary = deviation_stats(&map, 0.1).summary.unwrap();
    assert!((summary.median - 0.02).abs() < 1e-7, "{summary:?}");
    map.signed_mm.push(0.12);
    map.validity.push(Validity::Measured);
    let summary = deviation_stats(&map, 0.1).summary.unwrap();
    assert!((summary.median - 0.08).abs() < 1e-7, "{summary:?}");
}

#[test]
fn a_map_where_nothing_was_measured_reports_no_summary() {
    let map = DeviationMap {
        signed_mm: vec![0.0; 4],
        validity: vec![Validity::OutOfReach; 4],
    };
    let stats = deviation_stats(&map, 0.2);
    assert_eq!(stats.measured, 0);
    assert_eq!(stats.unmeasured.total(), 4);
    assert!(
        stats.summary.is_none(),
        "zero measured vertices must not produce a summary at all"
    );
}

#[test]
fn fewer_than_min_measured_yields_none_and_the_floor_itself_yields_some() {
    let below = deviation_stats(&all_measured(MIN_MEASURED - 1), 0.2);
    assert!(
        below.summary.is_none(),
        "{} measured vertices is one short of MIN_MEASURED",
        MIN_MEASURED - 1
    );

    let at_floor = deviation_stats(&all_measured(MIN_MEASURED), 0.2);
    assert!(
        at_floor.summary.is_some(),
        "{MIN_MEASURED} measured vertices clears the floor"
    );
}

#[test]
fn every_reason_a_vertex_is_grey_is_counted_on_its_own() {
    let map = DeviationMap {
        signed_mm: vec![0.0; 6],
        validity: vec![
            Validity::Measured,
            Validity::Excluded,
            Validity::Excluded,
            Validity::OutOfReach,
            Validity::NonFinite,
            Validity::DegenerateNormal,
        ],
    };
    let stats = deviation_stats(&map, 0.2);
    assert_eq!(stats.measured, 1);
    assert_eq!(stats.unmeasured.excluded, 2);
    assert_eq!(stats.unmeasured.out_of_reach, 1);
    assert_eq!(
        stats.unmeasured.unusable, 2,
        "a non-finite vertex and a degenerate normal are both bad data"
    );
    assert_eq!(stats.unmeasured.total(), 5, "and they still add up");
}

#[test]
fn the_reasons_survive_a_measurement_too_small_to_summarise() {
    let map = DeviationMap {
        signed_mm: vec![0.0; 3],
        validity: vec![Validity::Measured, Validity::Excluded, Validity::OutOfReach],
    };
    let stats = deviation_stats(&map, 0.2);
    assert!(stats.summary.is_none(), "one measured vertex says nothing");
    assert_eq!(stats.unmeasured.excluded, 1);
    assert_eq!(stats.unmeasured.out_of_reach, 1);
}

#[test]
fn a_measured_vertex_without_a_signed_value_is_unusable() {
    let map = DeviationMap {
        signed_mm: Vec::new(),
        validity: vec![Validity::Measured],
    };
    let stats = deviation_stats(&map, 0.2);
    assert_eq!(stats.measured, 0);
    assert_eq!(stats.unmeasured.unusable, 1);
    assert_eq!(stats.unmeasured.total(), 1);
}

#[test]
fn a_signed_value_without_validity_is_unusable() {
    let map = DeviationMap {
        signed_mm: vec![0.05, 0.05],
        validity: vec![Validity::Measured],
    };
    let stats = deviation_stats(&map, 0.2);
    assert_eq!(stats.measured, 1);
    assert_eq!(stats.unmeasured.unusable, 1);
    assert_eq!(stats.measured + stats.unmeasured.total(), 2);
}

#[test]
fn the_95th_percentile_is_the_nearest_rank_of_absolute_deviation() {
    let map = DeviationMap {
        signed_mm: (1_u8..=40).map(f32::from).collect(),
        validity: vec![Validity::Measured; 40],
    };
    let summary = deviation_stats(&map, 0.1).summary.unwrap();
    assert!((summary.p95 - 38.0).abs() < 1e-6, "{summary:?}");
    assert!((summary.max_abs - 40.0).abs() < 1e-6, "{summary:?}");
}

#[test]
fn the_95th_percentile_rounds_the_rank_up() {
    let map = DeviationMap {
        signed_mm: (1_u8..=32).map(f32::from).collect(),
        validity: vec![Validity::Measured; 32],
    };
    let summary = deviation_stats(&map, 0.1).summary.unwrap();
    assert!((summary.p95 - 31.0).abs() < 1e-6, "{summary:?}");
}

#[test]
fn within_tolerance_counts_magnitudes_at_the_tolerance_boundary() {
    let map = DeviationMap {
        signed_mm: (0..32)
            .map(|slot| if slot % 2 == 0 { 0.25 } else { -0.25 })
            .collect(),
        validity: vec![Validity::Measured; 32],
    };
    assert_eq!(
        deviation_stats(&map, 0.25)
            .summary
            .unwrap()
            .within_tolerance,
        1.0
    );
    assert_eq!(
        deviation_stats(&map, 0.249_999)
            .summary
            .unwrap()
            .within_tolerance,
        0.0
    );
}

#[test]
fn unmeasured_total_saturates_at_u32_max() {
    let counts = Unmeasured {
        excluded: u32::MAX,
        out_of_reach: 1,
        unusable: 1,
    };
    assert_eq!(counts.total(), u32::MAX);
}

#[test]
fn a_welded_map_weighed_by_corners_gives_the_soup_statistics() {
    let corners: Vec<u32> = (0..600_u32)
        .map(|corner| (corner * 7 + corner / 11) % 97)
        .collect();
    let welded = DeviationMap {
        signed_mm: (0..97_u8).map(|v| f32::from(v) * 0.003 - 0.1).collect(),
        validity: (0..97)
            .map(|v| match v % 13 {
                3 => Validity::Excluded,
                5 => Validity::OutOfReach,
                _ => Validity::Measured,
            })
            .collect(),
    };
    let soup = DeviationMap {
        signed_mm: corners
            .iter()
            .map(|&v| welded.signed_mm[v as usize])
            .collect(),
        validity: corners
            .iter()
            .map(|&v| welded.validity[v as usize])
            .collect(),
    };
    assert_eq!(
        deviation_stats_by_corner(&welded, &corners, 0.05),
        deviation_stats(&soup, 0.05)
    );
}

#[test]
fn the_summary_has_the_bits_of_sorting_every_value() {
    let tolerance = 0.3;
    for count in [32u32, 33, 5_000, 70_001] {
        // Repeats, both zeros and values that share their upper sixteen bits.
        let values: Vec<f32> = (0..count)
            .map(|vertex| {
                let bits = vertex.wrapping_mul(2_654_435_761);
                match bits % 11 {
                    0 => 0.0,
                    1 => -0.0,
                    2 => f32::from_bits(0x3f00_0000 | (bits >> 20)),
                    _ => f32::from_bits((bits & 0x83ff_ffff) | 0x3c00_0000),
                }
            })
            .collect();
        let wide: Vec<f64> = values.iter().copied().map(f64::from).collect();
        let mut sorted = wide.clone();
        sorted.sort_by(f64::total_cmp);
        let mut magnitudes: Vec<f64> = wide.iter().map(|value| value.abs()).collect();
        magnitudes.sort_by(f64::total_cmp);
        let half = wide.len() / 2;
        let median = if wide.len().is_multiple_of(2) {
            sorted[half - 1].midpoint(sorted[half])
        } else {
            sorted[half]
        };
        let rank = (1..=count)
            .find(|&at| f64::from(at) >= (f64::from(count) * 0.95).ceil())
            .unwrap();
        let below = magnitudes
            .iter()
            .filter(|&&value| value <= tolerance)
            .count();
        let expected = [
            f64::from(u32::try_from(below).unwrap()) / f64::from(count),
            wide.iter().map(|value| value.abs()).sum::<f64>() / f64::from(count),
            (wide.iter().map(|value| value * value).sum::<f64>() / f64::from(count)).sqrt(),
            median,
            magnitudes[rank as usize - 1],
            magnitudes[wide.len() - 1],
        ];

        let mut map = all_measured(count);
        map.signed_mm = values;
        let summary = deviation_stats(&map, tolerance).summary.unwrap();
        let found = [
            summary.within_tolerance,
            summary.mean_abs,
            summary.rms,
            summary.median,
            summary.p95,
            summary.max_abs,
        ];
        assert_eq!(
            found.map(f64::to_bits),
            expected.map(f64::to_bits),
            "{count}"
        );
    }
}
