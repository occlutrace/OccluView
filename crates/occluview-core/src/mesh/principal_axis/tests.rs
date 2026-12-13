use super::*;

fn assert_unit_and_orthogonal(axes: [Vec3; 3]) {
    for axis in axes {
        assert!(
            (axis.length() - 1.0).abs() < 1e-4,
            "axis not unit length: {axis} ({})",
            axis.length()
        );
    }
    assert!(axes[0].dot(axes[1]).abs() < 1e-4);
    assert!(axes[0].dot(axes[2]).abs() < 1e-4);
    assert!(axes[1].dot(axes[2]).abs() < 1e-4);
    // Right-handed: axes[2] must equal axes[0] x axes[1], not its negation.
    let cross = axes[0].cross(axes[1]);
    assert!(
        cross.distance(axes[2]) < 1e-3,
        "frame is not right-handed: cross={cross} axes[2]={}",
        axes[2]
    );
}

#[test]
fn elongated_cluster_reports_its_long_axis_first() {
    // Points scattered mostly along X (a stand-in for a bridge span / arch
    // long axis), with much smaller spread on Y and Z.
    let points: Vec<Vec3> = (0..40)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f32;
            Vec3::new(
                t * 2.0 - 40.0,
                (t * 0.7).sin() * 0.3,
                (t * 1.3).cos() * 0.15,
            )
        })
        .collect();
    let axes = principal_frame(points.into_iter())
        .expect("well-defined axes")
        .axes;
    assert_unit_and_orthogonal(axes);
    assert!(
        axes[0].x.abs() > 0.99,
        "long axis should align with X: {}",
        axes[0]
    );
}

#[test]
fn arch_like_curved_point_cloud_still_yields_a_stable_span_axis() {
    // A shallow U-shaped arc in the XZ plane, closer to a dental arch than
    // a straight line; its long axis should be the left-right spread (X).
    let points: Vec<Vec3> = (0..60)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f32 / 59.0; // 0..1
            let angle = (t - 0.5) * std::f32::consts::PI * 0.6;
            Vec3::new(
                angle.sin() * 30.0,
                (t * 11.0).sin() * 0.4,
                angle.cos() * 8.0,
            )
        })
        .collect();
    let axes = principal_frame(points.into_iter())
        .expect("well-defined axes")
        .axes;
    assert_unit_and_orthogonal(axes);
    assert!(
        axes[0].y.abs() < 0.2,
        "arch span axis should not tip into the vertical: {}",
        axes[0]
    );
}

#[test]
fn two_points_return_none() {
    assert!(principal_frame([Vec3::ZERO, Vec3::X].into_iter()).is_none());
}

#[test]
fn every_point_coincident_returns_none() {
    let points = vec![Vec3::new(5.0, 5.0, 5.0); 10];
    assert!(principal_frame(points.into_iter()).is_none());
}

#[test]
fn non_finite_points_are_skipped_not_propagated() {
    let mut points: Vec<Vec3> = (0..20)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            Vec3::new(i as f32, 0.0, 0.0)
        })
        .collect();
    points.push(Vec3::new(f32::NAN, f32::INFINITY, 0.0));
    let axes = principal_frame(points.into_iter())
        .expect("finite points still resolve axes")
        .axes;
    assert_unit_and_orthogonal(axes);
    assert!(axes[0].x.abs() > 0.99);
}

#[test]
fn perfectly_symmetric_cube_corners_still_produce_a_valid_orthonormal_frame() {
    // No unique long axis (all three extents equal), but the function must
    // still return a valid orthonormal right-handed frame.
    let points = vec![
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, -1.0, -1.0),
        Vec3::new(-1.0, 1.0, -1.0),
        Vec3::new(1.0, 1.0, -1.0),
        Vec3::new(-1.0, -1.0, 1.0),
        Vec3::new(1.0, -1.0, 1.0),
        Vec3::new(-1.0, 1.0, 1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ];
    let axes = principal_frame(points.into_iter())
        .expect("cube corners are non-degenerate")
        .axes;
    assert_unit_and_orthogonal(axes);
}

#[test]
fn is_deterministic_across_repeated_calls() {
    let points: Vec<Vec3> = (0..25)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f32;
            Vec3::new(t * 1.7, (t * 0.9).sin(), (t * 0.4).cos() * 2.0)
        })
        .collect();
    let a = principal_frame(points.iter().copied()).expect("frame");
    let b = principal_frame(points.iter().copied()).expect("frame");
    assert_eq!(a, b);
}

#[test]
fn diagonal_covariance_recovers_axis_aligned_eigenvectors() {
    // Covariance exactly diagonal (axis-aligned spread) with distinctly
    // different variances, so the ranking is unambiguous.
    let mut points = Vec::new();
    for &x in &[-3.0_f32, 3.0] {
        for &y in &[-2.0_f32, 2.0] {
            for &z in &[-1.0_f32, 1.0] {
                points.push(Vec3::new(x, y, z));
            }
        }
    }
    let axes = principal_frame(points.into_iter())
        .expect("axis-aligned axes")
        .axes;
    assert_unit_and_orthogonal(axes);
    assert!(axes[0].x.abs() > 0.99, "expected X first: {}", axes[0]);
    assert!(axes[1].y.abs() > 0.99, "expected Y second: {}", axes[1]);
    assert!(axes[2].z.abs() > 0.99, "expected Z third: {}", axes[2]);
}

#[test]
fn centroid_is_the_true_mean_of_the_points() {
    let points = [
        Vec3::new(2.0, 4.0, 6.0),
        Vec3::new(4.0, 8.0, 10.0),
        Vec3::new(6.0, 0.0, 2.0),
    ];
    let frame = principal_frame(points.into_iter()).expect("well-defined frame");
    assert!(
        frame.centroid.distance(Vec3::new(4.0, 4.0, 6.0)) < 1e-4,
        "expected the mean of the three points: {}",
        frame.centroid
    );
}

#[test]
fn centroid_skips_non_finite_points_like_the_axes_do() {
    let mut points: Vec<Vec3> = (0..20)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            Vec3::new(i as f32, 0.0, 0.0)
        })
        .collect();
    points.push(Vec3::new(f32::NAN, f32::INFINITY, 0.0));
    let frame = principal_frame(points.into_iter()).expect("finite points still resolve");
    // Mean of 0..=19 is 9.5; the non-finite point must not have polluted it.
    assert!(
        (frame.centroid.x - 9.5).abs() < 1e-4,
        "non-finite point should not skew the centroid: {}",
        frame.centroid
    );
    assert_eq!(frame.centroid.y, 0.0);
}
