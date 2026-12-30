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

#[test]
fn buckets_list_their_groups_in_ascending_order_with_matching_slots() {
    let positions = (0..5000u32).map(|i| {
        let i = f64::from(i);
        DVec3::new((i * 0.37).sin() * 3.0, (i * 0.11).cos() * 3.0, i % 7.0)
    });
    let grid = GroupGrid::build_with_cell_size(positions.clone(), DVec3::ZERO, 0.9);
    let mut listed = 0;
    for (key, bucket) in &grid.cells {
        assert!(bucket.is_sorted(), "bucket order is the insertion order");
        for (slot, &group) in bucket.iter().enumerate() {
            assert_eq!(grid.slots[group as usize], slot);
            assert_eq!(grid.keys[group as usize], *key);
        }
        listed += bucket.len();
    }
    assert_eq!(listed, positions.count());
}
