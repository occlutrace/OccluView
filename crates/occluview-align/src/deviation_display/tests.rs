//! Display-map tests: smoothing, holes, mismatch and cancellation.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test grid coordinates, triangle indices, and counts are small integers"
)]

use std::collections::{BTreeMap, BTreeSet};

use occluview_geometry::coincident_position_key;
use occluview_geometry::surface::{CancelFlag, Soup};

use super::{DISPLAY_PASSES, display_map, display_map_cancellable};
use crate::{DeviationMap, NO_DATA_COLOR, RampSettings, Validity, deviation_colors};

const SIDE: usize = 24;

fn grid() -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            positions.extend_from_slice(&[x as f32 * 0.1, y as f32 * 0.1, 0.0]);
        }
    }
    let mut indices = Vec::new();
    for y in 0..SIDE - 1 {
        for x in 0..SIDE - 1 {
            let a = (y * SIDE + x) as u32;
            let (b, c, d) = (a + 1, a + SIDE as u32, a + SIDE as u32 + 1);
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    (positions, indices)
}

fn soup_of(positions: &[f32], indices: &[u32]) -> (Vec<f32>, Vec<u32>) {
    let mut corners = Vec::new();
    for &index in indices {
        let at = index as usize * 3;
        corners.extend_from_slice(&positions[at..at + 3]);
    }
    let order = (0..indices.len() as u32).collect();
    (corners, order)
}

fn jitter(vertex: usize) -> f32 {
    let mut state = (vertex as u32)
        .wrapping_mul(2_654_435_761)
        .wrapping_add(12_345);
    state ^= state >> 15;
    state = state.wrapping_mul(2_246_822_519);
    state ^= state >> 13;
    (state % 2001) as f32 / 1000.0 - 1.0
}

fn measured(values: Vec<f32>) -> DeviationMap {
    let validity = vec![Validity::Measured; values.len()];
    DeviationMap {
        signed_mm: values,
        validity,
    }
}

fn soup<'a>(positions: &'a [f32], indices: &'a [u32]) -> Soup<'a> {
    Soup {
        positions,
        indices,
        mask: None,
    }
}

fn rms(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, count) = values.fold((0.0_f64, 0_usize), |(sum, count), value| {
        (sum + f64::from(value).powi(2), count + 1)
    });
    (sum / count as f64).sqrt() as f32
}

#[test]
fn single_vertex_noise_is_calmed_and_a_slope_survives() {
    let (positions, indices) = grid();
    let truth = |vertex: usize| (vertex % SIDE) as f32 * 0.002;
    let raw = measured(
        (0..SIDE * SIDE)
            .map(|vertex| truth(vertex) + 0.02 * jitter(vertex))
            .collect(),
    );
    let shown = display_map(&raw, soup(&positions, &indices));

    let interior = |vertex: &usize| {
        let (x, y) = (vertex % SIDE, vertex / SIDE);
        (4..SIDE - 4).contains(&x) && (4..SIDE - 4).contains(&y)
    };
    let error = |map: &DeviationMap| {
        rms((0..SIDE * SIDE)
            .filter(interior)
            .map(|vertex| map.signed_mm[vertex] - truth(vertex)))
    };
    assert!(
        error(&shown) < error(&raw) / 2.5,
        "noise {} was only calmed to {}",
        error(&raw),
        error(&shown)
    );
    assert_eq!(shown.validity, raw.validity);
}

#[test]
fn a_soup_is_smoothed_like_the_welded_mesh() {
    let (positions, indices) = grid();
    let (corner_positions, corner_indices) = soup_of(&positions, &indices);
    let by_vertex: Vec<f32> = (0..SIDE * SIDE).map(jitter).collect();
    let welded = display_map(&measured(by_vertex.clone()), soup(&positions, &indices));
    let by_corner: Vec<f32> = indices
        .iter()
        .map(|&index| by_vertex[index as usize])
        .collect();
    let exploded = display_map(
        &measured(by_corner),
        soup(&corner_positions, &corner_indices),
    );
    for (corner, &index) in indices.iter().enumerate() {
        assert!(
            (exploded.signed_mm[corner] - welded.signed_mm[index as usize]).abs() < 1e-6,
            "corner {corner} of vertex {index} disagrees with the welded mesh"
        );
    }
}

#[test]
fn what_was_not_measured_neither_changes_nor_leaks() {
    let (positions, indices) = grid();
    let mut raw = measured(vec![0.01; SIDE * SIDE]);
    let hole =
        |vertex: usize| (8..12).contains(&(vertex % SIDE)) && (8..12).contains(&(vertex / SIDE));
    for vertex in (0..SIDE * SIDE).filter(|&vertex| hole(vertex)) {
        raw.validity[vertex] = Validity::OutOfReach;
        raw.signed_mm[vertex] = 50.0;
    }
    let shown = display_map(&raw, soup(&positions, &indices));
    for vertex in 0..SIDE * SIDE {
        if hole(vertex) {
            assert_eq!(
                shown.signed_mm[vertex], 50.0,
                "an unmeasured value is left alone"
            );
        } else {
            assert!(
                (shown.signed_mm[vertex] - 0.01).abs() < 1e-6,
                "vertex {vertex} was pulled toward the hole: {}",
                shown.signed_mm[vertex]
            );
        }
    }
}

#[test]
fn a_map_out_of_step_with_its_mesh_is_returned_as_it_is() {
    let (positions, indices) = grid();
    let raw = measured(vec![0.5; 3]);
    assert_eq!(display_map(&raw, soup(&positions, &indices)), raw);
}

#[test]
fn a_map_whose_validity_lags_its_mesh_is_returned_as_it_is() {
    let (positions, indices) = grid();
    let mut raw = measured(vec![0.5; SIDE * SIDE]);
    raw.validity.truncate(3);
    assert_eq!(display_map(&raw, soup(&positions, &indices)), raw);
}

#[test]
fn a_non_finite_measured_value_neither_spreads_nor_colors_its_neighbors() {
    let (positions, indices) = grid();
    let mut raw = measured(vec![f32::MIN_POSITIVE; SIDE * SIDE]);
    let center = (SIDE / 2) * SIDE + SIDE / 2;
    raw.signed_mm[center] = f32::NAN;
    let shown = display_map(&raw, soup(&positions, &indices));
    assert!(shown.signed_mm[center].is_nan());
    for vertex in (0..SIDE * SIDE).filter(|vertex| *vertex != center) {
        assert_eq!(shown.signed_mm[vertex], raw.signed_mm[vertex]);
    }
    let colors = deviation_colors(&shown, &RampSettings::default());
    assert_eq!(colors[center], NO_DATA_COLOR);
}

#[test]
fn a_cancelled_display_pass_returns_none() {
    let (positions, indices) = grid();
    let raw = measured(vec![0.05; SIDE * SIDE]);
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert!(display_map_cancellable(&raw, soup(&positions, &indices), &cancel).is_none());
}

/// Value of a site and the positions it shares an edge with.
type Site = (Option<f32>, BTreeSet<[i32; 3]>);

/// The averages of one pass over sites sorted by position, the order the sums are defined in.
fn averaged_in_position_order(raw: &DeviationMap, moving: Soup<'_>) -> Vec<f32> {
    let points = moving.positions.as_chunks::<3>().0;
    let mut sites: BTreeMap<[i32; 3], Site> = BTreeMap::new();
    for (vertex, &point) in points.iter().enumerate() {
        let site = sites.entry(coincident_position_key(point)).or_default();
        let value = raw.signed_mm[vertex];
        if site.0.is_none() && raw.validity[vertex] == Validity::Measured && value.is_finite() {
            site.0 = Some(value);
        }
    }
    for triangle in moving.indices.as_chunks::<3>().0 {
        let keys = triangle.map(|vertex| coincident_position_key(points[vertex as usize]));
        for (from, to) in [(0, 1), (1, 2), (2, 0)] {
            if keys[from] != keys[to] {
                sites.get_mut(&keys[from]).unwrap().1.insert(keys[to]);
                sites.get_mut(&keys[to]).unwrap().1.insert(keys[from]);
            }
        }
    }
    let mut shown: BTreeMap<_, _> = sites.iter().map(|(key, site)| (*key, site.0)).collect();
    for _ in 0..DISPLAY_PASSES {
        let average = |(key, (_, neighbours)): (&[i32; 3], &Site)| {
            let own = shown[key]?;
            let around = neighbours.iter().filter_map(|other| shown[other]);
            let (sum, members) = around.fold((f64::from(own), 1.0), |(sum, members), value| {
                (sum + f64::from(value), members + 1.0)
            });
            Some((sum / members) as f32)
        };
        shown = sites.iter().map(|site| (*site.0, average(site))).collect();
    }
    points
        .iter()
        .zip(raw.signed_mm.iter().zip(&raw.validity))
        .map(|(&point, (&value, &state))| {
            let site = shown[&coincident_position_key(point)];
            if state == Validity::Measured && value.is_finite() {
                site.unwrap()
            } else {
                value
            }
        })
        .collect()
}

#[test]
fn the_averages_have_the_bits_of_summing_in_position_order() {
    let (positions, mut indices) = grid();
    // Triangles out of order, one with a repeated corner, so ids and positions disagree.
    let triangles = indices.len() / 3;
    for triangle in 0..triangles {
        let other = triangle * 367 % triangles;
        for corner in 0..3 {
            indices.swap(triangle * 3 + corner, other * 3 + (corner + 1) % 3);
        }
    }
    indices.extend_from_slice(&[5, 90, 5]);
    let (corner_positions, corner_indices) = soup_of(&positions, &indices);
    for (positions, indices) in [(positions, indices), (corner_positions, corner_indices)] {
        let mut raw = measured((0..positions.len() / 3).map(jitter).collect());
        for vertex in (0..raw.validity.len()).step_by(13) {
            raw.validity[vertex] = Validity::OutOfReach;
        }
        raw.signed_mm[1] = f32::NAN;
        let moving = soup(&positions, &indices);
        let bits =
            |values: Vec<f32>| -> Vec<u32> { values.into_iter().map(f32::to_bits).collect() };
        assert_eq!(
            bits(display_map(&raw, moving).signed_mm),
            bits(averaged_in_position_order(&raw, moving))
        );
    }
}
