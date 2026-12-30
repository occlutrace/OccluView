//! Tests for the nearest-surface index: build rules, exact queries, masks, control and memory.

#![allow(
    clippy::float_cmp,
    reason = "surface-index tests compare exact expected values"
)]

mod control;
mod exactness;
mod masking;
mod memory;
mod support;

use glam::{DAffine3, DMat3, DVec3};

use super::build::bounded_grid;
use super::{CELLS_PER_TRIANGLE, MAX_CELLS};
use crate::surface::grid::cell_count;
use crate::surface::{BuildOutcome, GeometryControl, GeometryStop, Soup, SurfaceIndex};
use support::{plane, soup};

#[test]
fn widely_separated_small_triangles_keep_a_bounded_surface_grid() {
    let positions = [
        0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0e30, 0.0, 0.0, 1.0e30, 1.0, 0.0, 1.0e30,
        0.0, 1.0,
    ];
    let indices = [0, 1, 2, 3, 4, 5];
    let index = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .expect("two finite triangles");
    assert_eq!(index.triangle_count(), 2);
    let hit = index
        .nearest(DVec3::new(0.1, 0.25, 0.25), 1.0)
        .expect("near triangle");
    assert_eq!(hit.triangle, 0);
    assert!((hit.point - DVec3::new(0.0, 0.25, 0.25)).length() < 1.0e-12);
}

#[test]
fn surface_area_counts_only_unmasked_non_degenerate_triangles() {
    let (positions, indices) = plane(8, 1.0);
    let whole = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    assert!((whole.surface_area_mm2() - 64.0).abs() < 1e-9);
    assert_eq!(whole.triangle_count(), 128);

    let mut mask = vec![0; positions.len() / 3];
    for (vertex, excluded) in mask.iter_mut().enumerate() {
        if positions[vertex * 3] < 4.0 {
            *excluded = 1;
        }
    }
    let masked = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&mask),
    })
    .unwrap();
    assert!((masked.surface_area_mm2() - 32.0).abs() < 1e-9);
    assert_eq!(masked.triangle_count(), 64);

    let mut with_degenerate = positions.clone();
    let degenerate_vertex = u32::try_from(with_degenerate.len() / 3).unwrap();
    with_degenerate.extend_from_slice(&[100.0, 100.0, 0.0, 101.0, 100.0, 0.0, 102.0, 100.0, 0.0]);
    let mut with_degenerate_indices = indices;
    with_degenerate_indices.extend_from_slice(&[
        degenerate_vertex,
        degenerate_vertex + 1,
        degenerate_vertex + 2,
    ]);
    let degenerate = SurfaceIndex::build(soup(&with_degenerate, &with_degenerate_indices)).unwrap();
    assert!((degenerate.surface_area_mm2() - 64.0).abs() < 1e-9);
    assert_eq!(degenerate.triangle_count(), 128);
}

#[test]
fn nothing_is_returned_beyond_the_radius() {
    let (positions, indices) = plane(4, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    assert!(index.nearest(DVec3::new(2.0, 2.0, 50.0), 1.0).is_none());
}

#[test]
fn build_refuses_empty_and_degenerate_input() {
    assert!(SurfaceIndex::build(soup(&[], &[])).is_none());
    let positions = [0.0; 9];
    let indices = [0, 1, 2];
    assert!(SurfaceIndex::build(soup(&positions, &indices)).is_none());
}

#[test]
fn build_ignores_out_of_range_and_non_finite_triangles() {
    let (mut positions, mut indices) = plane(4, 1.0);
    indices.extend_from_slice(&[9999, 10000, 10001]);
    let base = u32::try_from(positions.len() / 3).unwrap();
    positions.extend_from_slice(&[f32::NAN, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0]);
    indices.extend_from_slice(&[base, base + 1, base + 2]);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    assert_eq!(index.triangle_count(), 32);
    assert!(index.nearest(DVec3::new(1.5, 1.5, 1.0), 5.0).is_some());
}

#[test]
fn bounds_and_triangles_report_the_indexed_geometry_in_query_frame() {
    let (positions, indices) = plane(4, 1.0);
    let frame = DAffine3 {
        matrix3: DMat3::from_diagonal(DVec3::splat(2.0)),
        translation: DVec3::new(1.0, 0.0, 0.0),
    };
    let BuildOutcome::Complete(index) = SurfaceIndex::build_controlled(
        soup(&positions, &indices),
        frame,
        &GeometryControl::unlimited(),
    ) else {
        panic!("a finite frame over a plane must build");
    };
    assert_eq!(
        index.bounds(),
        (DVec3::new(1.0, 0.0, 0.0), DVec3::new(9.0, 8.0, 0.0))
    );
    let triangles: Vec<_> = index.triangles().collect();
    assert_eq!(triangles.len(), index.triangle_count());
    assert_eq!(triangles.len(), 32);
    assert_eq!(triangles[0].0, 0);
    assert_eq!(triangles[0].1[0], DVec3::new(1.0, 0.0, 0.0));
    assert!(
        triangles
            .iter()
            .all(|(_, _, normal)| normal.dot(DVec3::Z) > 0.99)
    );
}

#[test]
fn non_finite_build_frame_is_a_partial_numerical_stop() {
    let (positions, indices) = plane(4, 1.0);
    let control = GeometryControl::unlimited();
    let outcome = SurfaceIndex::build_controlled(
        soup(&positions, &indices),
        DAffine3 {
            matrix3: DMat3::from_diagonal(DVec3::splat(f64::INFINITY)),
            translation: DVec3::ZERO,
        },
        &control,
    );
    assert!(matches!(
        outcome,
        BuildOutcome::Partial {
            reason: GeometryStop::Numerical
        }
    ));
}

#[test]
fn singular_build_frame_is_not_orientation_coherent() {
    let (positions, indices) = plane(4, 1.0);
    let control = GeometryControl::unlimited();
    let BuildOutcome::Complete(index) = SurfaceIndex::build_controlled(
        soup(&positions, &indices),
        DAffine3 {
            matrix3: DMat3::from_diagonal(DVec3::new(1.0, 1.0, 0.0)),
            translation: DVec3::ZERO,
        },
        &control,
    ) else {
        panic!("a flattened plane is still a surface");
    };
    assert!(
        !index.orientation_coherent(),
        "a singular build frame must not report coherent orientation"
    );
}

#[test]
fn duplicated_triangle_soup_vertices_still_form_connected_components() {
    // Adjacent STL facets share positions, not ids: weld before choosing components.
    let positions = vec![
        0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0,
        10.0, 0.0, 0.0, 11.0, 0.0, 0.0, 10.0, 1.0, 0.0,
    ];
    let indices: Vec<u32> = (0..9).collect();
    let index = SurfaceIndex::build(soup(&positions, &indices)).expect("usable soup");

    assert_eq!(
        index.component_bounds().len(),
        2,
        "adjacent STL facets must not become separate pseudo-components"
    );
}

#[test]
fn signed_zero_duplicate_positions_weld_into_one_component() {
    let positions = vec![
        0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -0.0, -0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0,
    ];
    let indices = vec![0, 1, 2, 3, 4, 5];
    let index =
        SurfaceIndex::build(soup(&positions, &indices)).expect("two positive-area triangles");
    assert_eq!(
        index.component_bounds().len(),
        1,
        "positions that differ only in the sign of zero must weld into one component"
    );
}

#[test]
fn the_cell_size_follows_triangle_size() {
    let (coarse_positions, coarse_indices) = plane(4, 4.0);
    let (fine_positions, fine_indices) = plane(32, 0.25);
    let coarse = SurfaceIndex::build(soup(&coarse_positions, &coarse_indices)).unwrap();
    let fine = SurfaceIndex::build(soup(&fine_positions, &fine_indices)).unwrap();
    assert!(
        coarse.cell_size() > fine.cell_size() * 4.0,
        "coarse {} vs fine {}",
        coarse.cell_size(),
        fine.cell_size()
    );
    assert!(coarse.nearest(DVec3::new(6.0, 6.0, 1.0), 10.0).is_some());
    assert!(fine.nearest(DVec3::new(4.0, 4.0, 1.0), 10.0).is_some());
}

#[test]
fn a_very_large_scan_gets_cells_in_step_with_its_triangles() {
    let extent = DVec3::new(70.0, 60.0, 25.0);
    let cells = |triangles| cell_count(bounded_grid(extent, 0.05, triangles).1);
    assert_eq!(cells(1), cells(1_300_000));
    assert!(cells(1_300_000) <= MAX_CELLS);
    let large = cells(10_000_000);
    assert!(large > MAX_CELLS && large <= 10_000_000 * CELLS_PER_TRIANGLE);
}

#[test]
fn repeated_builds_answer_identically() {
    let (positions, indices) = plane(16, 0.5);
    let first = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let second = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    for k in 0..50 {
        let q = DVec3::new(f64::from(k) * 0.17, f64::from(k) * 0.09, 0.4);
        let a = first.nearest(q, 5.0);
        let b = second.nearest(q, 5.0);
        assert_eq!(a.map(|hit| hit.triangle), b.map(|hit| hit.triangle));
        assert_eq!(
            a.map(|hit| hit.point.to_array()),
            b.map(|hit| hit.point.to_array())
        );
        assert_eq!(a, b);
    }
}
