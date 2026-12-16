//! Cloud binning, area, and nearest-point lookup tests.

use glam::DVec3;

use super::*;

/// A 10 x 10 mm square in the plane z = 0, as quads of half a millimeter.
fn sheet(spacing: f64) -> Cloud {
    let mut gather = CloudBuilder::new(spacing);
    let at = |i: u32, j: u32| DVec3::new(f64::from(i) * 0.5, f64::from(j) * 0.5, 0.);
    for i in 0..20 {
        for j in 0..20 {
            gather.add_triangle([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            gather.add_triangle([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    gather.finish()
}

#[test]
fn a_large_triangle_is_cut_and_keeps_its_area() {
    let mut gather = CloudBuilder::new(1.);
    gather.add_triangle([
        DVec3::new(0., 0., 0.),
        DVec3::new(10., 0., 0.),
        DVec3::new(10., 10., 0.),
    ]);
    assert!((gather.area() - 50.).abs() < 1e-9);
    let cloud = gather.finish();
    assert!((cloud.area() - 50.).abs() < 1e-9);
    // Each representative covers under 1.5 square millimeters and at least 45 points remain.
    assert!(cloud.points.len() >= 45, "{}", cloud.points.len());
    assert!(cloud.points.iter().all(|point| point.area < 1.5));
}

#[test]
fn a_cloud_keeps_the_area_and_spreads_it_evenly() {
    let cloud = sheet(1.);
    assert!((cloud.area() - 100.).abs() < 1e-9);
    assert_eq!(cloud.points.len(), 100);
    for point in &cloud.points {
        assert!((point.area - 1.).abs() < 1e-9, "{}", point.area);
        assert!((point.normal - DVec3::Z).length() < 1e-12);
        assert!(point.anchor.z.abs() < 1e-12);
    }
}

#[test]
fn the_two_sides_of_a_thin_shell_stay_apart() {
    let mut gather = CloudBuilder::new(1.);
    let (a, b, c) = (
        DVec3::new(0., 0., 0.2),
        DVec3::new(0.9, 0., 0.2),
        DVec3::new(0., 0.9, 0.2),
    );
    gather.add_triangle([a, b, c]);
    let down = DVec3::new(0., 0., 0.4);
    gather.add_triangle([a + down, c + down, b + down]);
    let cloud = gather.finish();
    assert_eq!(cloud.points.len(), 2);
    assert!(cloud.points[0].normal.dot(cloud.points[1].normal) < -0.99);
}

#[test]
fn nearest_agrees_with_a_full_scan() {
    let cloud = sheet(0.5);
    for (index, query) in [
        DVec3::new(3.3, 4.1, 0.7),
        DVec3::new(-2., 5., 0.),
        DVec3::new(9.9, 9.9, -1.5),
        DVec3::new(30., 30., 30.),
    ]
    .into_iter()
    .enumerate()
    {
        let radius = 3.;
        let expected = cloud
            .points
            .iter()
            .enumerate()
            .map(|(ordinal, point)| (ordinal, point.position.distance_squared(query)))
            .filter(|(_, distance)| *distance <= radius * radius)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        let found = cloud.nearest(query, radius);
        assert_eq!(
            found.map(|(ordinal, _)| ordinal as usize),
            expected.map(|(ordinal, _)| ordinal),
            "query {index}"
        );
        let mut counted = 0;
        cloud.within(query, radius, |_, _| counted += 1);
        let brute = cloud
            .points
            .iter()
            .filter(|point| point.position.distance_squared(query) <= radius * radius)
            .count();
        assert_eq!(counted, brute, "query {index}");
    }
}

#[test]
fn nearest_and_within_treat_the_radius_as_inclusive() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::ZERO, DVec3::Z, 1., DVec3::ZERO);
    let cloud = gather.finish();
    let at = DVec3::new(1., 0., 0.);
    assert_eq!(cloud.nearest(at, 1.), Some((0, 1.)));
    assert!(cloud.nearest(DVec3::new(1. + 1e-9, 0., 0.), 1.).is_none());
    let mut inside = 0;
    cloud.within(at, 1., |_, _| inside += 1);
    assert_eq!(inside, 1);
    let mut outside = 0;
    cloud.within(DVec3::new(1. + 1e-9, 0., 0.), 1., |_, _| outside += 1);
    assert_eq!(outside, 0);
}

#[test]
fn equal_distances_resolve_to_the_lower_ordinal() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::new(0., 0., 0.), DVec3::Z, 1., DVec3::ZERO);
    gather.add(DVec3::new(2., 0., 0.), DVec3::Z, 1., DVec3::ZERO);
    let cloud = gather.finish();

    assert_eq!(cloud.nearest(DVec3::new(1., 0., 0.), 2.), Some((0, 1.)));
}

#[test]
fn surface_distance_reads_the_offset_over_the_patch_only() {
    let cloud = sheet(0.5);
    let over = cloud.surface_distance(DVec3::new(5.1, 5.2, 0.3), 0.5);
    assert!(over.is_some_and(|(_, offset)| (offset - 0.3).abs() < 1e-9));
    assert!(
        cloud
            .surface_distance(DVec3::new(12., 5., 0.1), 0.5)
            .is_none()
    );
    assert!(
        cloud
            .surface_distance(DVec3::new(5., 5., 0.8), 0.5)
            .is_none()
    );
}

#[test]
fn surface_distance_accepts_hits_on_the_radius_and_beside_limits() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::ZERO, DVec3::Z, 1., DVec3::ZERO);
    let cloud = gather.finish();
    assert_eq!(
        cloud.surface_distance(DVec3::new(0., 0., 0.5), 0.5),
        Some((0, 0.5))
    );
    assert!(
        cloud
            .surface_distance(DVec3::new(0., 0., 0.5 + 1e-9), 0.5)
            .is_none()
    );
    assert!(
        cloud
            .surface_distance(DVec3::new(1.5, 0., 0.), 2.)
            .is_some()
    );
    assert!(
        cloud
            .surface_distance(DVec3::new(1.5 + 1e-9, 0., 0.), 2.)
            .is_none()
    );
}

#[test]
fn surface_distance_searches_one_spacing_beyond_the_radius() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::ZERO, DVec3::Z, 1., DVec3::ZERO);
    let cloud = gather.finish();
    assert_eq!(
        cloud.surface_distance(DVec3::new(1., 0., 0.4), 0.5),
        Some((0, 0.4))
    );
}

#[test]
fn a_point_beside_the_patch_has_no_surface_distance() {
    let mut gather = CloudBuilder::new(1.);
    gather.add_triangle([
        DVec3::new(0., 0., 0.),
        DVec3::new(1.5, 0., 0.),
        DVec3::new(0., 1.5, 0.),
    ]);
    let cloud = gather.finish();
    assert!(
        cloud.surface_distance(DVec3::new(5., 0., 0.), 5.).is_none(),
        "the patch does not extend to the query"
    );
}

#[test]
fn a_coarser_cloud_stands_for_the_same_area() {
    let fine = sheet(0.25);
    let coarse = fine.coarser(1.);
    assert!((coarse.area() - fine.area()).abs() < 1e-9);
    assert_eq!(coarse.points.len(), 100);
}

#[test]
fn non_finite_samples_are_dropped() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::new(f64::NAN, 0., 0.), DVec3::Z, 1., DVec3::ZERO);
    gather.add(DVec3::new(f64::INFINITY, 0., 0.), DVec3::Z, 1., DVec3::ZERO);
    assert_eq!(gather.area(), 0.);
    assert!(gather.finish().points.is_empty());
}

#[test]
fn an_extreme_position_is_dropped_without_counting_its_area() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::new(1e10, 0., 0.), DVec3::Z, 1., DVec3::ZERO);
    assert_eq!(gather.area(), 0.);
    assert!(gather.finish().points.is_empty());
}

#[test]
fn a_wide_extent_grows_the_cell_until_the_grid_fits() {
    let mut gather = CloudBuilder::new(1.);
    let far = DVec3::new(1e8, 0., 0.);
    gather.add(DVec3::ZERO, DVec3::Z, 1., DVec3::ZERO);
    gather.add(far, DVec3::Z, 1., far);
    let cloud = gather.finish();

    assert_eq!(cloud.nearest(DVec3::ZERO, 1.), Some((0, 0.)));
    assert_eq!(cloud.nearest(far, 1.), Some((1, 0.)));
}

#[test]
fn an_empty_cloud_has_zero_bounds() {
    let cloud = CloudBuilder::new(1.).finish();
    assert_eq!(cloud.bounds(), (DVec3::ZERO, DVec3::ZERO));
}

#[test]
fn a_non_finite_query_has_no_neighbor() {
    let cloud = sheet(0.5);
    let query = DVec3::new(f64::NAN, 0., 0.);
    assert_eq!(cloud.nearest(query, 3.), None);
    let mut visited = 0;
    cloud.within(query, 3., |_, _| visited += 1);
    assert_eq!(visited, 0);
}

#[test]
fn an_authored_normal_replaces_the_winding_normal() {
    let mut gather = CloudBuilder::new(1.);
    gather.add_triangle_with_normal(
        [
            DVec3::new(0., 0., 0.),
            DVec3::new(0.4, 0., 0.),
            DVec3::new(0., 0.4, 0.),
        ],
        Some(-DVec3::Z),
    );
    let cloud = gather.finish();
    assert_eq!(cloud.points.len(), 1);
    assert!(cloud.points[0].normal.dot(-DVec3::Z) > 0.999);
}

#[test]
fn a_zero_area_or_non_finite_triangle_adds_nothing() {
    let mut gather = CloudBuilder::new(1.);
    gather.add_triangle([DVec3::ZERO, DVec3::X, DVec3::new(2., 0., 0.)]);
    gather.add_triangle([DVec3::ZERO, DVec3::new(f64::NAN, 0., 0.), DVec3::Y]);
    assert_eq!(gather.area(), 0.);
    assert!(gather.finish().points.is_empty());
}

#[test]
fn representatives_keep_first_fill_order_and_bounds() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::new(5., 0., 0.), DVec3::Z, 1., DVec3::new(5., 0., 0.));
    gather.add(DVec3::ZERO, DVec3::Z, 1., DVec3::ZERO);
    let cloud = gather.finish();
    assert_eq!(cloud.points.len(), 2);
    assert_eq!(cloud.points[0].position, DVec3::new(5., 0., 0.));
    assert_eq!(cloud.points[1].position, DVec3::ZERO);
    assert_eq!(cloud.bounds(), (DVec3::ZERO, DVec3::new(5., 0., 0.)));
}

#[test]
fn invalid_radii_have_no_neighbor_or_cells() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::ZERO, DVec3::Z, 1., DVec3::ZERO);
    let cloud = gather.finish();
    for radius in [-1., 0., f64::NAN, f64::INFINITY] {
        assert_eq!(cloud.nearest(DVec3::ZERO, radius), None, "{radius}");
        let mut visited = 0;
        cloud.within(DVec3::ZERO, radius, |_, _| visited += 1);
        assert_eq!(visited, 0, "{radius}");
    }
}

#[test]
fn a_far_query_with_a_large_radius_stays_inside_the_grid() {
    let mut gather = CloudBuilder::new(1.);
    gather.add(DVec3::ZERO, DVec3::Z, 1., DVec3::ZERO);
    let cloud = gather.finish();
    let query = DVec3::new(1.0e6, 0., 0.);
    assert_eq!(cloud.nearest(query, 1.0e6), Some((0, 1.0e12)));
    let mut visited = 0;
    cloud.within(query, 1.0e6, |ordinal, squared| {
        assert_eq!((ordinal, squared), (0, 1.0e12));
        visited += 1;
    });
    assert_eq!(visited, 1);
}

#[test]
fn a_wide_radius_agrees_with_a_full_scan() {
    let cloud = sheet(0.5);
    let query = DVec3::new(3.3, 4.1, 0.7);
    let radius = 100.;
    let expected = cloud
        .points
        .iter()
        .enumerate()
        .map(|(ordinal, point)| (ordinal, point.position.distance_squared(query)))
        .filter(|(_, distance)| *distance <= radius * radius)
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    assert_eq!(
        cloud
            .nearest(query, radius)
            .map(|(ordinal, _)| ordinal as usize),
        expected.map(|(ordinal, _)| ordinal)
    );
    let mut visited = 0;
    cloud.within(query, radius, |ordinal, _| {
        assert!(
            cloud.points[ordinal as usize]
                .position
                .distance_squared(query)
                <= radius * radius
        );
        visited += 1;
    });
    assert_eq!(visited, cloud.points.len());
}
