//! Property tests for triangle and segment projection.

use glam::{DVec2, DVec3};
use occluview_geometry::{closest_param_on_segment_2d, closest_point_on_triangle};
use proptest::prelude::*;

proptest! {
    #[test]
    fn projected_point_is_no_farther_than_any_triangle_vertex(
        point in prop::array::uniform3(-100.0f64..100.0),
        a in prop::array::uniform3(-100.0f64..100.0),
        b in prop::array::uniform3(-100.0f64..100.0),
        c in prop::array::uniform3(-100.0f64..100.0),
    ) {
        let (point, a, b, c) = (
            DVec3::from_array(point),
            DVec3::from_array(a),
            DVec3::from_array(b),
            DVec3::from_array(c),
        );
        let projected = closest_point_on_triangle(point, a, b, c);
        prop_assert!(projected.is_finite());
        let distance = (point - projected).length();
        for vertex in [a, b, c] {
            prop_assert!(distance <= (point - vertex).length() + 1e-9);
        }
        let repeated = closest_point_on_triangle(projected, a, b, c);
        prop_assert!(
            (repeated - projected).length() <= 1e-7 * (1.0 + projected.length())
        );
    }

    #[test]
    fn segment_projection_stays_in_range_and_measures_distance(
        point in prop::array::uniform2(-100.0f32..100.0),
        a in prop::array::uniform2(-100.0f32..100.0),
        b in prop::array::uniform2(-100.0f32..100.0),
    ) {
        let (point, a, b) = (
            DVec2::from_array(point.map(f64::from)),
            DVec2::from_array(a.map(f64::from)),
            DVec2::from_array(b.map(f64::from)),
        );
        let (parameter, squared) = closest_param_on_segment_2d(
            point.as_vec2(),
            a.as_vec2(),
            b.as_vec2(),
        );
        prop_assert!((0.0..=1.0).contains(&parameter));
        prop_assert!(squared.is_finite() && squared >= 0.0);
        let projected = a + (b - a) * f64::from(parameter);
        let expected = (point - projected).length_squared();
        let tolerance = 1e-3 * (1.0 + expected);
        prop_assert!((f64::from(squared) - expected).abs() <= tolerance);
        prop_assert!(f64::from(squared) <= (point - a).length_squared() + tolerance);
        prop_assert!(f64::from(squared) <= (point - b).length_squared() + tolerance);
    }
}
