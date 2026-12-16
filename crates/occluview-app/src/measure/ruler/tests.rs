//! Tests for ruler endpoint resolution and foot-on-line placement.

#![expect(
    clippy::float_cmp,
    reason = "ruler fixtures assert exact lengths and line parameters"
)]
use glam::Vec3;

use super::{Ruler, RulerEnd, RulerSegment, foot_on_line, line_place_under_ray, resolve_rulers};

fn free(a: Vec3, b: Vec3) -> Ruler {
    Ruler {
        a,
        end: RulerEnd::Point(b),
    }
}

fn perpendicular(a: Vec3, base: usize) -> Ruler {
    Ruler {
        a,
        end: RulerEnd::FootOn(base),
    }
}

fn on_line(a: Vec3, base: usize, t: f32) -> Ruler {
    Ruler {
        a,
        end: RulerEnd::OnLine { base, t },
    }
}

fn angle(segment: &RulerSegment) -> f64 {
    segment
        .foot
        .and_then(|foot| foot.angle_deg)
        .expect("an angle to the base")
}

#[test]
fn perpendicular_reads_the_3d_distance_to_the_premolar_line() {
    let left_premolar = Vec3::new(-16.5, 0.0, 0.0);
    let right_premolar = Vec3::new(16.5, 2.0, 0.0);
    let incisal = Vec3::new(0.5, 18.0, 3.0);
    let segments = resolve_rulers(&[
        free(left_premolar, right_premolar),
        perpendicular(incisal, 0),
    ]);
    let perpendicular = segments[1];
    let line = right_premolar - left_premolar;
    let leg = perpendicular.a - perpendicular.b;
    assert!(
        leg.dot(line).abs() < 1.0e-4,
        "the reading must stand at 90 degrees on the base line"
    );
    let expected = f64::from((incisal - left_premolar).cross(line).length() / line.length());
    assert!((perpendicular.distance_mm() - expected).abs() < 1.0e-4);
    let (_, t) = foot_on_line(incisal, left_premolar, right_premolar);
    let on_line = left_premolar + line * t;
    assert!(perpendicular.b.distance(on_line) < 1.0e-5);
    let foot = perpendicular.foot.expect("ends on a line");
    assert_eq!(foot.base, 0);
    assert!(foot.perpendicular);
    assert!((angle(&perpendicular) - 90.0).abs() < 1.0e-3);
}

#[test]
fn a_place_on_the_line_reads_its_3d_length_and_the_smaller_angle() {
    let rulers = [
        free(Vec3::ZERO, Vec3::X * 20.0),
        on_line(Vec3::new(15.0, 5.0, 0.0), 0, 0.5),
        on_line(Vec3::new(5.0, 5.0, 0.0), 0, 0.5),
        on_line(Vec3::new(10.0, 3.0, 4.0), 0, 0.5),
    ];
    let segments = resolve_rulers(&rulers);
    let toward_end = segments[1];
    assert_eq!(toward_end.b, Vec3::new(10.0, 0.0, 0.0));
    assert!((toward_end.distance_mm() - 50.0_f64.sqrt()).abs() < 1.0e-6);
    assert!((angle(&toward_end) - 45.0).abs() < 1.0e-4);
    let foot = toward_end.foot.expect("ends on a line");
    assert!(!foot.perpendicular);
    assert_eq!(foot.t, 0.5);
    assert!(
        (angle(&segments[2]) - 45.0).abs() < 1.0e-4,
        "the smaller angle, not its 135 degree supplement"
    );
    assert_eq!(segments[3].distance_mm(), 5.0);
    assert!(
        (angle(&segments[3]) - 90.0).abs() < 1.0e-4,
        "a ruler square to the line in 3D reads 90 degrees"
    );
}

#[test]
fn a_place_on_the_line_follows_the_base_and_keeps_its_share_of_it() {
    let mut rulers = vec![
        free(Vec3::ZERO, Vec3::X * 10.0),
        on_line(Vec3::new(3.0, 5.0, 0.0), 0, 0.25),
    ];
    assert_eq!(resolve_rulers(&rulers)[1].b, Vec3::new(2.5, 0.0, 0.0));
    rulers[0].end = RulerEnd::Point(Vec3::X * 20.0);
    assert_eq!(resolve_rulers(&rulers)[1].b, Vec3::new(5.0, 0.0, 0.0));
    rulers[1].a = Vec3::new(-7.0, 1.0, 0.0);
    let moved = resolve_rulers(&rulers)[1];
    assert_eq!(moved.b, Vec3::new(5.0, 0.0, 0.0));
    assert!(
        angle(&moved) < 5.0,
        "a start moved along the line flattens it"
    );
}

#[test]
fn a_foot_beyond_the_base_ends_lies_on_the_extension() {
    let (foot, t) = foot_on_line(Vec3::new(10.0, 3.0, 0.0), Vec3::ZERO, Vec3::X * 4.0);
    assert_eq!(foot, Vec3::new(10.0, 0.0, 0.0));
    assert_eq!(t, 2.5);
    let (foot, t) = foot_on_line(Vec3::new(-2.0, 3.0, 0.0), Vec3::ZERO, Vec3::X * 4.0);
    assert_eq!(foot, Vec3::new(-2.0, 0.0, 0.0));
    assert_eq!(t, -0.5);
    let segments = resolve_rulers(&[
        free(Vec3::ZERO, Vec3::X * 4.0),
        on_line(Vec3::new(9.0, 3.0, 0.0), 0, 1.5),
    ]);
    assert_eq!(segments[1].b, Vec3::new(6.0, 0.0, 0.0));
}

#[test]
fn a_degenerate_base_measures_to_its_point_not_nan() {
    let p = Vec3::new(1.0, 2.0, 3.0);
    let segments = resolve_rulers(&[
        free(p, p),
        perpendicular(Vec3::new(4.0, 6.0, 3.0), 0),
        on_line(Vec3::new(4.0, 6.0, 3.0), 0, 0.7),
    ]);
    for segment in &segments[1..] {
        assert_eq!(segment.b, p);
        assert_eq!(segment.distance_mm(), 5.0);
        assert_eq!(
            segment.foot.and_then(|foot| foot.angle_deg),
            None,
            "a base with no direction has no angle to report"
        );
    }
    let (foot, t) = foot_on_line(Vec3::ONE, Vec3::NAN, Vec3::ZERO);
    assert!(
        foot.is_nan() && t == 0.0,
        "a poisoned base must not invent a foot"
    );
}

#[test]
fn a_base_line_shorter_than_the_direction_floor_has_no_angle() {
    let segments = resolve_rulers(&[
        free(Vec3::ZERO, Vec3::X * 5.0e-4),
        on_line(Vec3::new(0.0, 10.0, 0.0), 0, 0.5),
    ]);
    let segment = segments[1];
    assert_eq!(segment.b, Vec3::ZERO);
    assert_eq!(segment.foot.and_then(|foot| foot.angle_deg), None);
}

#[test]
fn moving_the_base_keeps_the_right_angle() {
    let mut rulers = vec![
        free(Vec3::ZERO, Vec3::X * 10.0),
        perpendicular(Vec3::new(3.0, 5.0, 0.0), 0),
    ];
    let before = resolve_rulers(&rulers)[1];
    assert_eq!(before.b, Vec3::new(3.0, 0.0, 0.0));
    rulers[0].end = RulerEnd::Point(Vec3::new(10.0, 10.0, 0.0));
    let after = resolve_rulers(&rulers)[1];
    let line = Vec3::new(10.0, 10.0, 0.0);
    assert!((after.a - after.b).dot(line).abs() < 1.0e-4);
    assert!(after.b.distance(Vec3::new(4.0, 4.0, 0.0)) < 1.0e-5);
}

#[test]
fn a_ruler_can_end_on_a_ruler_that_itself_ends_on_a_line() {
    let segments = resolve_rulers(&[
        free(Vec3::ZERO, Vec3::X * 10.0),
        perpendicular(Vec3::new(4.0, 8.0, 0.0), 0),
        perpendicular(Vec3::new(9.0, 2.0, 0.0), 1),
        on_line(Vec3::new(9.0, 2.0, 0.0), 1, 0.5),
    ]);
    assert_eq!(segments[1].b, Vec3::new(4.0, 0.0, 0.0));
    assert_eq!(segments[2].b, Vec3::new(4.0, 2.0, 0.0));
    assert_eq!(segments[2].distance_mm(), 5.0);
    assert_eq!(segments[3].b, Vec3::new(4.0, 4.0, 0.0));
}

#[test]
fn resolve_keeps_one_segment_per_ruler_even_for_a_dangling_base() {
    let segments = resolve_rulers(&[
        perpendicular(Vec3::ONE, 3),
        on_line(Vec3::ONE, 5, 0.5),
        free(Vec3::ZERO, Vec3::X),
    ]);
    assert_eq!(segments.len(), 3);
    assert_eq!(segments[0].distance_mm(), 0.0);
    assert_eq!(segments[1].distance_mm(), 0.0);
    assert_eq!(segments[2].b, Vec3::X);
}

#[test]
fn a_pointer_ray_picks_the_place_on_the_line_it_passes_closest_to() {
    let (a, b) = (Vec3::ZERO, Vec3::X * 10.0);
    let t = line_place_under_ray(a, b, Vec3::new(3.0, 5.0, 40.0), -Vec3::Z).expect("a place");
    assert!((t - 0.3).abs() < 1.0e-6);
    let (a, b) = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -20.0));
    let origin = Vec3::new(0.0, 30.0, 10.0);
    let target = Vec3::new(0.0, 0.0, -15.0);
    let t = line_place_under_ray(a, b, origin, target - origin).expect("a place");
    assert!((t - 0.75).abs() < 1.0e-5);
    let t = line_place_under_ray(Vec3::ZERO, Vec3::X, Vec3::new(3.0, 0.0, 9.0), -Vec3::Z)
        .expect("a place");
    assert!((t - 3.0).abs() < 1.0e-6);
}

#[test]
fn a_ray_along_the_line_or_a_degenerate_line_picks_no_place() {
    assert_eq!(
        line_place_under_ray(Vec3::ZERO, Vec3::X, Vec3::new(-5.0, 0.0, 0.0), Vec3::X),
        None,
        "seen end-on every place is under the same pixel"
    );
    assert_eq!(
        line_place_under_ray(Vec3::ONE, Vec3::ONE, Vec3::Z * 5.0, -Vec3::Z),
        None
    );
    assert_eq!(
        line_place_under_ray(Vec3::ZERO, Vec3::X, Vec3::Z * 5.0, Vec3::ZERO),
        None
    );
    assert_eq!(
        line_place_under_ray(Vec3::ZERO, Vec3::X, Vec3::NAN, -Vec3::Z),
        None
    );
}
