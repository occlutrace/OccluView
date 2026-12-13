use super::super::SurfaceIndex;
use super::support::{assert_same, awkward_mesh, plane, sheet_3_4_5, soup, Xorshift};
use glam::DVec3;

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
fn the_walk_answers_exactly_as_a_full_scan_does() {
    let (positions, indices) = awkward_mesh();
    let index = SurfaceIndex::build(soup(&positions, &indices)).unwrap();
    let mut scatter = Xorshift::new();

    // A box well wider than the mesh, so a good share of the queries start
    // outside it, and several radii, so some answers land beyond reach.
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

    // Grid vertices, edge midpoints, and the diagonal each quad is split on:
    // every one of these sits on geometry two or more triangles share, so the
    // answer is decided by the tie-break and nothing else.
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

    // The gap between the slabs and the sheet: inside the mesh box, far from
    // any triangle. This is the query that has nothing to find and must still
    // agree, including on finding nothing.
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

    // A query 15 mm above a near-sheet vertex and 15 mm below a far-sheet
    // vertex: equal distance in binary, so the lower triangle index must win.
    let query = DVec3::new(3.0, 4.0, 15.0);
    let hit = index.nearest(query, 20.0).unwrap();
    assert!(
        hit.triangle < far_triangles,
        "the equal-distance triangle with the lower index must win, got {}",
        hit.triangle
    );
    assert_same(&index, query, 20.0);
}
