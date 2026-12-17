use super::*;

#[test]
fn huge_radius_query_returns_every_group_without_overflow() {
    let grid = GroupGrid::build_with_cell_size(
        [DVec3::ZERO, DVec3::X, DVec3::Y].into_iter(),
        DVec3::ZERO,
        1.0,
    );
    let mut found = Vec::new();
    for radius in [f64::from(i32::MAX), f64::MAX] {
        grid.query_radius(DVec3::ZERO, radius, &mut found);
        assert_eq!(found, [0, 1, 2]);
    }
}
