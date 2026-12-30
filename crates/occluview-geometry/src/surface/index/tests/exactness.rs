//! Exactness tests for surface index queries.

use glam::{DAffine3, DMat3, DVec3};

use super::support::{Xorshift, assert_same, awkward_mesh, plane, sheet_3_4_5, soup};
use crate::surface::{BuildOutcome, GeometryControl, SurfaceIndex};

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
    assert!(
        index.nearest(above_vertex, f64::NAN).is_none(),
        "a NaN radius must yield no hit"
    );
    assert!(
        index
            .nearest(DVec3::new(f64::INFINITY, 0.0, 0.0), 10.0)
            .is_none(),
        "a non-finite query point must yield no hit"
    );
}

#[test]
fn huge_finite_radius_returns_the_true_nearest_point() {
    let (positions, indices) = plane(32, 0.25);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let hit = index
        .nearest(DVec3::new(4.0, 4.0, 1.0), f64::MAX)
        .expect("the plane is within any finite radius");
    assert!(
        (hit.point - DVec3::new(4.0, 4.0, 0.0)).length() < 1e-9,
        "expected the foot at (4, 4, 0), got {:?}",
        hit.point
    );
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
fn reversed_triangle_winding_reverses_the_normal() {
    let (positions, indices) = plane(4, 1.0);
    let reversed: Vec<u32> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|triangle| [triangle[0], triangle[2], triangle[1]])
        .collect();
    let index = SurfaceIndex::build(soup(&positions, &reversed)).unwrap();
    let hit = index.nearest(DVec3::new(1.5, 1.5, 3.0), 10.0).unwrap();
    assert!(
        hit.normal.dot(DVec3::NEG_Z) > 0.99,
        "reversed winding must give a -Z normal, got {:?}",
        hit.normal
    );
}

#[test]
fn border_flag_is_set_only_for_open_border_features() {
    let (positions, indices) = plane(4, 1.0);
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let interior = index.nearest(DVec3::new(1.5, 1.5, 3.0), 10.0).unwrap();
    assert!(
        !interior.on_border,
        "an interior face hit is not on the border"
    );
    let border = index.nearest(DVec3::new(-3.0, 2.0, 0.0), 10.0).unwrap();
    assert!(
        border.on_border,
        "a point on the x = 0 edge is on the border"
    );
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
    sheet_3_4_5(30.0, &mut positions, &mut indices);
    let far_triangles = u32::try_from(indices.len() / 3).unwrap();
    sheet_3_4_5(0.0, &mut positions, &mut indices);

    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    assert!(
        (index.cell_size() - 10.0).abs() < 1e-12,
        "the fixture depends on a 10 mm cell, got {}",
        index.cell_size()
    );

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
fn a_tie_with_a_corner_one_ulp_inside_a_cell_face_keeps_the_lower_source() {
    // Both facets tie at the query; the distant ballast triangle widens the cell.
    let positions = [
        -5.0f32, 0.0, 0.0, -8.0, 0.0, 0.0, -5.0, -4.0, 0.0, 3.0, 4.0, 0.0, 6.0, 4.0, 0.0, 3.0, 8.0,
        0.0, -41.0, 0.0, 0.0, -33.0, 0.0, 0.0, -37.0, 5.0, 0.0,
    ];
    let indices = [0u32, 1, 2, 3, 4, 5, 6, 7, 8];
    let scale = 1.0 + 19.0 * f64::EPSILON;
    let shift = scale - (5.0 - 4.0 * scale * scale).sqrt();
    let frame = DAffine3 {
        matrix3: DMat3::from_diagonal(DVec3::splat(scale)),
        translation: DVec3::new(shift, -2.0 * shift, 0.0),
    };
    let BuildOutcome::Complete(index) = SurfaceIndex::build_controlled(
        soup(&positions, &indices),
        frame,
        &GeometryControl::unlimited(),
    ) else {
        panic!("exact synthetic index");
    };
    assert!(
        index.cell_size() > 10.0,
        "the fixture needs a cell wider than the tie, got {}",
        index.cell_size()
    );
    let hit = index
        .nearest(DVec3::ZERO, 10.0)
        .expect("both facets are inside the radius");
    assert_eq!(
        hit.triangle, 0,
        "the equal-distance facet with the lower source must win, got {}",
        hit.triangle
    );
    assert_same(&index, DVec3::ZERO, 10.0);
}

#[test]
fn nearest_accepts_a_hit_at_exactly_the_radius() {
    // The squared radius rounds below the squared distance here.
    let positions = [0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, -1.0, 0.0];
    let index = SurfaceIndex::build(soup(&positions, &[0, 1, 2])).unwrap();
    let point = DVec3::ONE;
    let radius = point.distance(DVec3::ZERO);

    assert!(radius * radius < point.length_squared());
    assert!(index.nearest(point, radius).is_some());
}
