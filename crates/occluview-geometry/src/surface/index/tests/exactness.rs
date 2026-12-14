use std::time::Duration;

use glam::DVec3;

use crate::surface::{
    CancelFlag, GeometryControl, GeometryLimits, QueryOutcome, Soup, SurfaceQueryScratch,
};
use super::super::SurfaceIndex;
use super::support::{
    assert_same, awkward_mesh, brute_nearest, plane, sheet_3_4_5, soup, Xorshift,
};

#[test]
fn nearest_on_a_plane_is_the_foot_of_the_perpendicular() {
    let (positions, indices) = plane(8, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let hit = index.nearest(DVec3::new(3.3, 4.7, 2.5), 10.0).unwrap();
    assert!((hit.point.x - 3.3).abs() < 1e-6);
    assert!((hit.point.y - 4.7).abs() < 1e-6);
    assert!(hit.point.z.abs() < 1e-6);
}

#[test]
fn nearest_radius_boundary_is_inclusive() {
    let (positions, indices) = plane(4, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let above_vertex = DVec3::new(2.0, 2.0, 1.0);

    assert!(
        index.nearest(above_vertex, 1.0).is_some(),
        "a point exactly one radius from the surface must be inside the query"
    );
    assert!(
        index.nearest(above_vertex, 1.0 - 1e-9).is_none(),
        "a point just beyond the radius must be outside"
    );
    assert!(index.nearest(above_vertex, 0.0).is_none());
    assert!(index.nearest(above_vertex, -1.0).is_none());
    assert!(index.nearest(above_vertex, f64::INFINITY).is_none());
}

#[test]
fn the_normal_is_the_geometric_plane_normal() {
    let (positions, indices) = plane(4, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let hit = index.nearest(DVec3::new(1.5, 1.5, 3.0), 10.0).unwrap();
    assert!((hit.normal.dot(DVec3::Z).abs() - 1.0).abs() < 1e-9);
    assert!((hit.normal.length() - 1.0).abs() < 1e-9);
}

#[test]
fn a_query_beside_the_sheet_snaps_to_its_edge() {
    let (positions, indices) = plane(4, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let hit = index.nearest(DVec3::new(-3.0, 2.0, 0.0), 10.0).unwrap();
    assert!(
        hit.point.x.abs() < 1e-6,
        "expected the x = 0 border, got {hit:?}"
    );
}

#[test]
fn triangle_winding_sets_the_normal_sign() {
    let (positions, indices) = plane(4, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let hit = index.nearest(DVec3::new(1.5, 1.5, 3.0), 10.0).unwrap();
    assert!(
        hit.normal.dot(DVec3::Z) > 0.99,
        "counter-clockwise winding must give a +Z normal, got {:?}",
        hit.normal
    );
}

#[test]
fn border_flag_is_set_only_for_open_border_features() {
    let (positions, indices) = plane(4, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let interior = index.nearest(DVec3::new(1.5, 1.5, 3.0), 10.0).unwrap();
    assert!(!interior.on_border, "an interior face hit is not on the border");
    let border = index.nearest(DVec3::new(-3.0, 2.0, 0.0), 10.0).unwrap();
    assert!(border.on_border, "a point on the x = 0 edge is on the border");
}

#[test]
fn the_walk_answers_exactly_as_a_full_scan_does() {
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let mut scatter = Xorshift::new();

    let low = DVec3::new(-20.0, -20.0, -12.0);
    let high = DVec3::new(22.0, 22.0, 12.0);
    for _ in 0..1_500 {
        let point = scatter.point(low, high);
        for radius in [0.35, 1.0, 2.0, 5.0, 40.0] {
            assert_same(&index, point, radius);
        }
    }
}

#[test]
fn a_query_on_a_shared_edge_breaks_the_tie_the_same_way_a_full_scan_does() {
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();

    // Vertices, edge midpoints and quad diagonals exercise the tie-break.
    for j in 0..11 {
        for i in 0..11 {
            let x = f64::from(i) * 0.9;
            let y = f64::from(j) * 0.9;
            for offset in [
                DVec3::ZERO,
                DVec3::new(0.45, 0.0, 0.0),
                DVec3::new(0.0, 0.45, 0.0),
                DVec3::new(0.45, 0.45, 0.0),
            ] {
                let on_surface = DVec3::new(x, y, 0.0) + offset;
                for lift in [0.0, 0.4, -0.4] {
                    assert_same(&index, on_surface + DVec3::Z * lift, 2.0);
                }
            }
        }
    }
}

#[test]
fn queries_in_empty_space_agree_with_a_full_scan_too() {
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let mut scatter = Xorshift::new();

    // Between the flat sheet and the far slabs, so a 1 mm radius still misses probes.
    let low = DVec3::new(-13.0, -13.0, -5.5);
    let high = DVec3::new(15.0, 15.0, -1.0);
    let mut misses = 0;
    for _ in 0..600 {
        let point = scatter.point(low, high);
        for radius in [1.0, 5.0, 12.0] {
            assert_same(&index, point, radius);
        }
        if index.nearest(point, 1.0).is_none() {
            misses += 1;
        }
    }
    assert!(misses > 100, "the empty region was not empty: {misses}");
}

#[test]
fn a_tie_one_shell_further_out_still_wins_on_the_lower_index() {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    // The far sheet is built first, so it holds the lower triangle indices.
    sheet_3_4_5(30.0, &mut positions, &mut indices);
    let far_triangles = u32::try_from(indices.len() / 3).unwrap();
    sheet_3_4_5(0.0, &mut positions, &mut indices);

    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    assert!(
        (index.cell_size() - 10.0).abs() < 1e-12,
        "the fixture depends on a 10 mm cell, got {}",
        index.cell_size()
    );

    // Equal distance to both sheets, so the lower triangle index must win.
    let query = DVec3::new(3.0, 4.0, 15.0);
    let hit = index.nearest(query, 20.0).unwrap();
    assert!(
        hit.triangle < far_triangles,
        "the equal-distance triangle with the lower index must win, got {}",
        hit.triangle
    );
    assert_same(&index, query, 20.0);
}

#[test]
fn overlapping_buckets_reuse_distances_without_changing_exact_hits() {
    let (positions, indices) = plane(6, 1.);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    for lift in [0., 0.5, 2.] {
        let point = DVec3::new(index.cell_size(), index.cell_size(), lift);
        let control = GeometryControl::new(
            CancelFlag::new(),
            Duration::from_secs(10),
            GeometryLimits {
                triangle_tests: 72,
                single_query_tests: 72,
                ..GeometryLimits::default()
            },
        );
        let actual = index.nearest_controlled(point, 5., &control);
        assert_eq!(
            actual,
            QueryOutcome::Complete(brute_nearest(&index, point, 5.))
        );
        assert!(control.counters().triangle_tests <= 72);
    }
}

#[test]
fn small_index_query_evaluates_each_triangle_at_most_once() {
    let positions = [0., 0., 0., 10., 0., 0., 0., 10., 0.];
    let indices: Vec<_> = (0..512).flat_map(|_| [0, 1, 2]).collect();
    let index = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .unwrap();
    let control = GeometryControl::unlimited();
    let QueryOutcome::Complete(Some(hit)) =
        index.nearest_controlled(DVec3::new(2., 2., 3.), 5., &control)
    else {
        panic!("complete finite query required");
    };
    assert!(hit.point.distance(DVec3::new(2., 2., 0.)) < 1e-12);
    assert_eq!(hit.triangle, 0);
    assert!(
        control.counters().triangle_tests <= 512,
        "bucket visits repeated distance arithmetic: {:?}",
        control.counters()
    );
}

#[test]
fn triangle_bounds_preserve_exact_queries_under_distance_cap() {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for triangle in 0..256u32 {
        let x = if triangle == 0 { 0. } else { 20. };
        positions.extend([x, 0., 0., x + 10., 0., 0., x, 10., 0.]);
        indices.extend([triangle * 3, triangle * 3 + 1, triangle * 3 + 2]);
    }
    let index = SurfaceIndex::build(Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    })
    .unwrap();
    let point = DVec3::new(2., 2., 0.1);
    let expected = index.nearest(point, 1.).unwrap();
    let control = GeometryControl::new(
        CancelFlag::new(),
        Duration::MAX,
        GeometryLimits {
            triangle_tests: 16,
            ..GeometryLimits::default()
        },
    );
    let actual = index.nearest_controlled(point, 1., &control);
    assert_eq!(actual, QueryOutcome::Complete(Some(expected)));
    assert_eq!(expected.triangle, 0);
    assert!(control.counters().triangle_tests <= 16);
}

#[test]
fn coherent_queries_reuse_a_recomputed_facet_bound() {
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let point = DVec3::new(18.25, 18.75, 4.);
    let control = GeometryControl::unlimited();
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    let expected = QueryOutcome::Complete(brute_nearest(&index, point, 10.));
    assert_eq!(
        index.nearest_with_scratch(point, 10., &mut scratch),
        expected
    );
    let before = control.counters().operations;
    for _ in 0..100 {
        assert_eq!(
            index.nearest_with_scratch(point, 10., &mut scratch),
            expected
        );
    }
    let warm = control.counters().operations - before;
    let before = control.counters().operations;
    for _ in 0..100 {
        assert_eq!(index.nearest_controlled(point, 10., &control), expected);
    }
    let cold = control.counters().operations - before;
    assert!(warm < cold, "warm {warm}, cold {cold}");
}

#[test]
fn recomputed_hint_is_tested_once_without_losing_source_ties() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let index = SurfaceIndex::build(soup(&positions, &[0, 1, 2])).unwrap();
    let control = GeometryControl::unlimited();
    let mut scratch = SurfaceQueryScratch::new(&control).unwrap();
    for i in 0..16u32 {
        let point = DVec3::new(0.2 + f64::from(i) * 0.01, 0.3, 0.5);
        let before = control.counters().triangle_tests;
        assert_eq!(
            index.nearest_with_scratch(point, 1., &mut scratch),
            QueryOutcome::Complete(brute_nearest(&index, point, 1.))
        );
        assert_eq!(control.counters().triangle_tests - before, 1);
    }
    let duplicate = SurfaceIndex::build(soup(&positions, &[0, 1, 2, 0, 1, 2])).unwrap();
    scratch.hint = Some((1, duplicate.corners[1]));
    let point = DVec3::new(0.2, 0.3, 0.5);
    let expected = brute_nearest(&duplicate, point, 1.).unwrap();
    assert_eq!(expected.triangle, 0);
    assert_eq!(
        duplicate.nearest_with_scratch(point, 1., &mut scratch),
        QueryOutcome::Complete(Some(expected))
    );
    drop(scratch);
    assert_eq!(control.counters().memory_bytes, 0);
}
