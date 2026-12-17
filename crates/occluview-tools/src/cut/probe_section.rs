//! Section-plane geometry for the wall-thickness probe: the cut disc through a
//! probe chord and the in-slice wall measurement.

use glam::{Vec2, Vec3};
use occluview_render::slice_view_basis;

use crate::cut::cut_manipulator::{DiscPose, MAX_DISC_RADIUS_MM, MIN_DISC_RADIUS_MM};

/// Smallest probe chord accepted for disc placement, in millimeters.
const MIN_CHORD_MM: f32 = 1.0e-4;

/// Hits closer than this are the probe's own segment, not the far wall.
const SELF_HIT_EPS_MM: f32 = 1.0e-3;

/// Disc radius multiplier per wall thickness; a domain value, not a layout step.
const RADIUS_PER_THICKNESS: f32 = 4.0_f32;

/// Cut disc whose plane contains the probe chord; `None` for a degenerate chord or
/// non-finite input.
#[must_use]
pub fn disc_pose_through_chord(entry: Vec3, exit: Vec3, scale_hint: f32) -> Option<DiscPose> {
    let chord = exit - entry;
    let chord_len_sq = chord.length_squared();
    if !entry.is_finite()
        || !chord.is_finite()
        || !scale_hint.is_finite()
        || !chord_len_sq.is_finite()
        || chord_len_sq < MIN_CHORD_MM.powi(2)
    {
        return None;
    }
    let dir = chord.normalize();
    let reference = least_parallel_axis(dir);
    let mut normal = dir.cross(reference);
    if normal.length_squared() < f32::EPSILON {
        normal = dir.any_orthonormal_vector();
    }
    let plane_normal = normal.normalize_or_zero();
    if plane_normal.length_squared() < 0.5 {
        return None;
    }
    let thickness = chord.length();
    let cap = (scale_hint * 0.5).clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM);
    let radius_mm = (thickness * RADIUS_PER_THICKNESS).clamp(MIN_DISC_RADIUS_MM, cap);
    Some(DiscPose {
        center: entry,
        plane_normal,
        radius_mm,
    })
}

/// The world axis least parallel to `dir`; ties resolve X < Y < Z.
fn least_parallel_axis(dir: Vec3) -> Vec3 {
    let (ax, ay, az) = (dir.x.abs(), dir.y.abs(), dir.z.abs());
    if ax <= ay && ax <= az {
        Vec3::X
    } else if ay <= az {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliceProbe {
    pub entry: Vec3,
    pub exit: Vec3,
    pub thickness_mm: f32,
}

#[must_use]
pub fn slice_wall_thickness(
    click_world: Vec3,
    normal: Vec3,
    segments: &[(Vec3, Vec3)],
) -> Option<SliceProbe> {
    if !click_world.is_finite()
        || !normal.is_finite()
        || normal.length_squared() <= f32::EPSILON
        || segments.is_empty()
    {
        return None;
    }
    let (right, up) = slice_view_basis(normal);
    let origin = click_world;
    let to_2d = |world: Vec3| -> Vec2 {
        let d = world - origin;
        Vec2::new(right.dot(d), up.dot(d))
    };
    let segments_2d: Vec<(Vec2, Vec2)> = segments
        .iter()
        .filter(|&&(a, b)| {
            a.is_finite() && b.is_finite() && (b - a).length_squared() > MIN_CHORD_MM.powi(2)
        })
        .map(|&(a, b)| (to_2d(a), to_2d(b)))
        .collect();
    if segments_2d.is_empty() {
        return None;
    }
    let probe = wall_thickness_2d(Vec2::ZERO, &segments_2d)?;
    let to_world = |p: Vec2| origin + right * p.x + up * p.y;
    Some(SliceProbe {
        entry: to_world(probe.entry),
        exit: to_world(probe.exit),
        thickness_mm: probe.thickness_mm,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WallProbe2d {
    entry: Vec2,
    exit: Vec2,
    thickness_mm: f32,
}

/// Snap `click` to the nearest segment and measure across its normal; `None` without an
/// opposite edge.
#[must_use]
fn wall_thickness_2d(click: Vec2, segments: &[(Vec2, Vec2)]) -> Option<WallProbe2d> {
    if !click.is_finite() {
        return None;
    }
    let (origin_index, entry) = nearest_segment_point(click, segments)?;
    let (a, b) = segments[origin_index];
    let along = (b - a).normalize_or_zero();
    if along.length_squared() < 0.5 {
        return None;
    }
    let perp = Vec2::new(-along.y, along.x);
    let mut best: Option<(f32, Vec2)> = None;
    for dir in [perp, -perp] {
        if let Some(t) = nearest_ray_crossing(entry, dir, segments, origin_index)
            && best.is_none_or(|(best_t, _)| t < best_t)
        {
            best = Some((t, entry + dir * t));
        }
    }
    let (thickness_mm, exit) = best?;
    Some(WallProbe2d {
        entry,
        exit,
        thickness_mm,
    })
}

fn nearest_segment_point(click: Vec2, segments: &[(Vec2, Vec2)]) -> Option<(usize, Vec2)> {
    let mut best: Option<(f32, usize, Vec2)> = None;
    for (index, &(a, b)) in segments.iter().enumerate() {
        if !a.is_finite() || !b.is_finite() || (b - a).length_squared() <= MIN_CHORD_MM.powi(2) {
            continue;
        }
        let (t, dist_sq) = occluview_geometry::closest_param_on_segment_2d(click, a, b);
        let point = a + (b - a) * t;
        if best.is_none_or(|(best_dist, _, _)| dist_sq < best_dist) {
            best = Some((dist_sq, index, point));
        }
    }
    best.map(|(_, index, point)| (index, point))
}

/// Nearest `t > SELF_HIT_EPS_MM` where the ray crosses another segment; `dir` is unit.
fn nearest_ray_crossing(
    origin: Vec2,
    dir: Vec2,
    segments: &[(Vec2, Vec2)],
    skip_index: usize,
) -> Option<f32> {
    let mut nearest: Option<f32> = None;
    for (index, &(p, q)) in segments.iter().enumerate() {
        if index == skip_index {
            continue;
        }
        if !p.is_finite() || !q.is_finite() || (q - p).length_squared() <= MIN_CHORD_MM.powi(2) {
            continue;
        }
        let Some(t) = ray_segment_t(origin, dir, p, q) else {
            continue;
        };
        if t > SELF_HIT_EPS_MM && nearest.is_none_or(|best| t < best) {
            nearest = Some(t);
        }
    }
    nearest
}

/// Ray parameter `t` where the ray meets the segment; `None` on parallel or miss.
fn ray_segment_t(origin: Vec2, dir: Vec2, seg_a: Vec2, seg_b: Vec2) -> Option<f32> {
    let edge = seg_b - seg_a;
    let denom = cross_2d(dir, edge);
    if denom.abs() <= f32::EPSILON {
        return None;
    }
    let to_start = seg_a - origin;
    let ray_t = cross_2d(to_start, edge) / denom;
    let edge_s = cross_2d(to_start, dir) / denom;
    if !ray_t.is_finite() || !(0.0..=1.0).contains(&edge_s) {
        return None;
    }
    Some(ray_t)
}

fn cross_2d(u: Vec2, v: Vec2) -> f32 {
    u.x * v.y - u.y * v.x
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, reason = "test bodies unwrap expected geometry")]
    use super::*;

    #[test]
    fn plane_contains_the_chord_and_centers_on_entry() {
        let entry = Vec3::new(1.0, 2.0, 3.0);
        let exit = Vec3::new(1.0, 2.0, 1.0);
        let pose = disc_pose_through_chord(entry, exit, 40.0).expect("pose");
        assert_eq!(pose.center, entry, "disc centers on the entry point");
        let chord = exit - entry;
        assert!(
            pose.plane_normal.dot(chord).abs() < 1.0e-5,
            "normal not perpendicular to the chord: {}",
            pose.plane_normal
        );
        assert!(pose.plane_normal.dot(entry - pose.center).abs() < 1.0e-5);
        assert!(pose.plane_normal.dot(exit - pose.center).abs() < 1.0e-5);
        assert!((pose.plane_normal.length() - 1.0).abs() < 1.0e-5);
    }

    #[test]
    fn plane_from_chord_is_deterministic() {
        let entry = Vec3::new(-4.0, 0.5, 2.0);
        let exit = Vec3::new(-4.6, 0.5, 3.1);
        let a = disc_pose_through_chord(entry, exit, 30.0).expect("pose a");
        let b = disc_pose_through_chord(entry, exit, 30.0).expect("pose b");
        assert_eq!(a, b, "same inputs must give an identical pose");
    }

    #[test]
    fn degenerate_and_non_finite_chords_plant_nothing() {
        let p = Vec3::new(2.0, 2.0, 2.0);
        assert!(
            disc_pose_through_chord(p, p, 40.0).is_none(),
            "entry == exit"
        );
        assert!(
            disc_pose_through_chord(p, Vec3::NAN, 40.0).is_none(),
            "NaN exit"
        );
        assert!(
            disc_pose_through_chord(Vec3::new(f32::INFINITY, 0.0, 0.0), p, 40.0).is_none(),
            "non-finite entry"
        );
        for scale_hint in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                disc_pose_through_chord(p, Vec3::new(2.0, 2.0, 4.0), scale_hint).is_none(),
                "non-finite scale hint {scale_hint}"
            );
        }
    }

    #[test]
    fn radius_tracks_thickness_and_is_capped_by_scale() {
        let thin =
            disc_pose_through_chord(Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0), 100.0).expect("pose");
        assert!((thin.radius_mm - 8.0).abs() < 1.0e-4, "2mm*4 = 8mm radius");
        let capped =
            disc_pose_through_chord(Vec3::ZERO, Vec3::new(0.0, 0.0, 5.0), 6.0).expect("pose");
        assert!(capped.radius_mm <= 3.0 + 1.0e-4, "scale_hint*0.5 caps it");
        assert!(capped.radius_mm >= MIN_DISC_RADIUS_MM);
    }

    fn parallel_walls() -> Vec<(Vec2, Vec2)> {
        vec![
            (Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)),
            (Vec2::new(0.0, 2.0), Vec2::new(10.0, 2.0)),
        ]
    }

    #[test]
    fn parallel_walls_measure_the_gap_across_the_normal() {
        let probe = wall_thickness_2d(Vec2::new(5.0, -0.3), &parallel_walls()).expect("probe");
        assert!((probe.entry - Vec2::new(5.0, 0.0)).length() < 1.0e-4);
        assert!((probe.exit - Vec2::new(5.0, 2.0)).length() < 1.0e-4);
        assert!(
            (probe.thickness_mm - 2.0).abs() < 1.0e-4,
            "{}",
            probe.thickness_mm
        );
    }

    fn l_with_far_wall() -> Vec<(Vec2, Vec2)> {
        vec![
            (Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)),
            (Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)),
            (Vec2::new(0.0, 6.0), Vec2::new(10.0, 6.0)),
        ]
    }

    #[test]
    fn in_slice_probe_picks_the_true_nearest_opposite_segment() {
        let probe = wall_thickness_2d(Vec2::new(3.0, 0.1), &l_with_far_wall()).expect("probe");
        assert!((probe.entry - Vec2::new(3.0, 0.0)).length() < 1.0e-4);
        assert!(
            (probe.exit - Vec2::new(3.0, 6.0)).length() < 1.0e-4,
            "exit must be the exact intersection on the far wall, got {}",
            probe.exit
        );
        assert!((probe.thickness_mm - 6.0).abs() < 1.0e-4);
    }

    #[test]
    fn open_edge_with_no_opposite_wall_reads_nothing() {
        let lone = vec![(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0))];
        assert!(wall_thickness_2d(Vec2::new(5.0, 0.2), &lone).is_none());
    }

    #[test]
    fn empty_contour_is_a_no_op() {
        assert!(wall_thickness_2d(Vec2::ZERO, &[]).is_none());
    }

    #[test]
    fn world_probe_round_trips_through_the_plane_basis() {
        let normal = Vec3::Z;
        let segments = vec![
            (Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)),
            (Vec3::new(0.0, 2.0, 0.0), Vec3::new(10.0, 2.0, 0.0)),
        ];
        let click = Vec3::new(5.0, -0.3, 0.0);
        let probe = slice_wall_thickness(click, normal, &segments).expect("probe");
        assert!(
            (probe.thickness_mm - 2.0).abs() < 1.0e-3,
            "{}",
            probe.thickness_mm
        );
        assert!(probe.entry.z.abs() < 1.0e-4 && probe.exit.z.abs() < 1.0e-4);
        assert!(probe.entry.distance(Vec3::new(5.0, 0.0, 0.0)) < 1.0e-3);
        assert!(probe.exit.distance(Vec3::new(5.0, 2.0, 0.0)) < 1.0e-3);
    }

    #[test]
    fn non_finite_plane_inputs_plant_no_point_or_wall_reading() {
        let p = Vec3::new(2.0, 2.0, 2.0);
        let chord = disc_pose_through_chord(p, Vec3::new(2.0, 2.0, 4.0), 40.0);
        assert!(chord.is_some());

        let segments = vec![(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0))];
        assert!(slice_wall_thickness(Vec3::ZERO, Vec3::NAN, &segments).is_none());
        assert!(slice_wall_thickness(Vec3::ZERO, Vec3::ZERO, &segments).is_none());
        assert!(
            slice_wall_thickness(
                Vec3::ZERO,
                Vec3::Z,
                &[(Vec3::NAN, Vec3::ZERO), (Vec3::ZERO, Vec3::NAN)]
            )
            .is_none()
        );
    }

    #[test]
    fn a_degenerate_segment_cannot_hide_the_opposite_wall() {
        let walls = vec![
            (Vec2::new(5.0, 0.0), Vec2::new(5.0, 0.0)),
            (Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)),
            (Vec2::new(0.0, 2.0), Vec2::new(10.0, 2.0)),
        ];
        let probe = wall_thickness_2d(Vec2::new(5.0, 0.0), &walls).expect("probe");
        assert!((probe.thickness_mm - 2.0).abs() < 1.0e-4);
        assert!((probe.exit - Vec2::new(5.0, 2.0)).length() < 1.0e-4);
    }
}
