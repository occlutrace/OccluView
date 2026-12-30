use super::*;

#[test]
fn spatial_partition_labels_match_the_distance_graph() {
    let points: Vec<_> = (0..96u32)
        .map(|n| {
            DVec3::new(
                f64::from(n * 37 % 101) / 20.0,
                f64::from(n * 17 % 97) / 20.0,
                f64::from(n * 23 % 89) / 20.0,
            )
        })
        .collect();
    for radius in [0.2, 0.75, 3.0] {
        let mut labels = vec![usize::MAX; points.len()];
        let mut count = 0;
        for seed in 0..points.len() {
            if labels[seed] != usize::MAX {
                continue;
            }
            let mut pending = vec![seed];
            labels[seed] = count;
            while let Some(point) = pending.pop() {
                for other in 0..points.len() {
                    if labels[other] == usize::MAX
                        && points[point].distance(points[other]) <= radius
                    {
                        labels[other] = count;
                        pending.push(other);
                    }
                }
            }
            count += 1;
        }
        assert_eq!(connected_components(&points, radius), (labels, count));
    }
    for scale in [1.0e-200, 1.0e200] {
        let points = [DVec3::ZERO, DVec3::X * scale, DVec3::X * (scale * 10.0)];
        assert_eq!(
            connected_components(&points, scale * 2.0),
            (vec![0, 0, 1], 2)
        );
    }
    assert_eq!(connected_components(&[], 1.0), (vec![], 0));
    assert_eq!(connected_components(&[DVec3::ZERO], 1.0), (vec![0], 1));
}

#[test]
fn component_labels_are_translation_invariant_at_large_coordinates() {
    let points = [
        DVec3::ZERO,
        DVec3::new(0.5, 0.0, 0.0),
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.5, 0.0, 0.0),
    ];
    let expected = connected_components(&points, 0.75);
    assert_eq!(expected, (vec![0, 0, 1, 1], 2));
    for offset in [
        DVec3::splat(1.0e10),
        DVec3::splat(-1.0e10),
        DVec3::splat(1.0e14),
    ] {
        let translated = points.map(|point| point + offset);
        assert_eq!(
            connected_components(&translated, 0.75),
            expected,
            "{offset}"
        );
    }
}

#[test]
fn extreme_coordinate_patches_are_never_merged_by_grid_saturation() {
    let points = [
        DVec3::splat(f64::from(f32::MAX)),
        DVec3::splat(f64::from(f32::MAX) / 2.0),
        DVec3::splat(-f64::from(f32::MAX)),
    ];
    assert_eq!(connected_components(&points, 3.0), (vec![0, 1, 2], 3));
}

#[test]
fn a_nonpositive_or_nonfinite_radius_keeps_every_point_separate() {
    let points = [DVec3::ZERO, DVec3::X];
    for radius in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(connected_components(&points, radius), (vec![0, 1], 2));
    }
}

#[test]
fn a_nonfinite_point_keeps_every_point_separate() {
    let points = [DVec3::ZERO, DVec3::new(f64::NAN, 0.0, 0.0)];
    assert_eq!(connected_components(&points, 1.0), (vec![0, 1], 2));
}

#[test]
fn audit_contact_047_1_exact_radius_points_are_connected() {
    let offset = DVec3::splat(1.0);
    let radius = offset.length();
    assert_eq!(
        connected_components(&[DVec3::ZERO, offset], radius),
        (vec![0, 0], 1),
        "a pair whose Euclidean distance equals radius_mm is within the radius"
    );
}
