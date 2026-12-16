//! Axis-aligned box in millimeters for framing, cut-view sizing and ray picking.

use glam::Vec3;

use crate::units::Millimeters;

/// Axis-aligned box in millimeters.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Aabb {
    /// Corner with the smallest coordinate on every axis.
    pub min: Vec3,
    /// Corner with the largest coordinate on every axis.
    pub max: Vec3,
}

impl Aabb {
    /// First hit of a unit `direction` ray; `None` on a miss, empty box, zero direction or
    /// non-finite input. A ray starting inside returns its origin.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the intersection point is range-checked before narrowing to f32"
    )]
    pub fn ray_entry(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        if self.is_empty()
            || !self.min.is_finite()
            || !self.max.is_finite()
            || !origin.is_finite()
            || !direction.is_finite()
            || direction.abs().max_element() <= 0.0
        {
            return None;
        }
        let origin = origin.as_dvec3();
        let direction = direction.as_dvec3();
        let min = self.min.as_dvec3();
        let max = self.max.as_dvec3();
        let mut t_min = 0.0_f64;
        let mut t_max = f64::INFINITY;
        for axis in 0..3 {
            let o = origin[axis];
            let d = direction[axis];
            let axis_min = min[axis];
            let axis_max = max[axis];
            if d == 0.0 {
                if o < axis_min || o > axis_max {
                    return None;
                }
                continue;
            }
            let mut t0 = (axis_min - o) / d;
            let mut t1 = (axis_max - o) / d;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            t_min = t_min.max(t0);
            t_max = t_max.min(t1);
            if t_max < t_min {
                return None;
            }
        }
        let t = if t_min >= 0.0 { t_min } else { t_max };
        if !t.is_finite() || t < 0.0 {
            return None;
        }
        let point = origin + direction * t;
        let point = point.to_array();
        if point
            .iter()
            .any(|value| !value.is_finite() || value.abs() > f64::from(f32::MAX))
        {
            return None;
        }
        Some(Vec3::from_array(point.map(|value| value as f32)))
    }

    /// The identity for [`Aabb::enclose_point`] and [`Aabb::enclose_box`].
    pub const EMPTY: Self = Self {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    /// Box spanning `min` to `max`, without checking their order.
    #[must_use]
    #[inline]
    pub const fn from_min_max(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    /// Grow the box to contain `p`.
    #[inline]
    #[must_use]
    pub fn enclose_point(mut self, p: Vec3) -> Self {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
        self
    }

    /// Returns [`Aabb::EMPTY`] if `points` is empty.
    #[inline]
    #[must_use]
    pub fn enclose_points(points: impl IntoIterator<Item = Vec3>) -> Self {
        points.into_iter().fold(Self::EMPTY, Aabb::enclose_point)
    }

    /// Union with `other`; an empty box is the identity.
    #[inline]
    #[must_use]
    pub fn enclose_box(self, other: Aabb) -> Self {
        if other.is_empty() {
            return self;
        }
        if self.is_empty() {
            return other;
        }
        self.enclose_point(other.min).enclose_point(other.max)
    }

    /// True when `min.x > max.x`; only the x axis is checked.
    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.min.x > self.max.x
    }

    /// Midpoint between `min` and `max`, in millimeters; non-finite for [`Aabb::EMPTY`].
    #[inline]
    #[must_use]
    pub fn center(self) -> Vec3 {
        Vec3::new(
            self.min.x.midpoint(self.max.x),
            self.min.y.midpoint(self.max.y),
            self.min.z.midpoint(self.max.z),
        )
    }

    /// Extent along each axis, in millimeters; non-finite for [`Aabb::EMPTY`].
    #[inline]
    #[must_use]
    pub fn size(self) -> Vec3 {
        self.max - self.min
    }

    /// Per-axis dimensions in millimeters as `[width, height, depth]`.
    #[inline]
    #[must_use]
    pub fn dimensions_mm(self) -> [Millimeters; 3] {
        let s = self.size();
        [
            Millimeters::new(s.x),
            Millimeters::new(s.y),
            Millimeters::new(s.z),
        ]
    }

    /// Radius of the tightest sphere around the box; non-finite for [`Aabb::EMPTY`].
    #[inline]
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the f64 half diagonal narrows to the f32 radius, saturating to infinity above f32::MAX"
    )]
    pub fn half_diagonal(self) -> f32 {
        (self.max.as_dvec3() * 0.5 - self.min.as_dvec3() * 0.5).length() as f32
    }
}

/// Normalize a finite nonzero direction without overflowing on large components.
pub(crate) fn normalized_direction(direction: Vec3) -> Option<Vec3> {
    if !direction.is_finite() {
        return None;
    }
    let scale = direction.abs().max_element();
    if scale <= 0.0 {
        return None;
    }
    let scaled = direction / scale;
    let length = scaled.length();
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    let normalized = scaled / length;
    normalized.is_finite().then_some(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_empty() {
        assert!(Aabb::EMPTY.is_empty());
    }

    #[test]
    fn enclose_single_point() {
        let b = Aabb::EMPTY.enclose_point(Vec3::new(1.0, 2.0, 3.0));
        assert!(!b.is_empty());
        assert_eq!(b.min, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(b.max, Vec3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn enclose_two_points_grows_bounds() {
        let b = Aabb::enclose_points([Vec3::new(-1.0, 0.0, 0.0), Vec3::new(2.0, 4.0, -3.0)]);
        assert_eq!(b.min, Vec3::new(-1.0, 0.0, -3.0));
        assert_eq!(b.max, Vec3::new(2.0, 4.0, 0.0));
        assert_eq!(b.center(), Vec3::new(0.5, 2.0, -1.5));
    }

    #[test]
    fn enclose_box_unions_two_boxes() {
        let a = Aabb::from_min_max(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 2.0, 3.0));
        let b = Aabb::from_min_max(Vec3::new(-1.0, 1.0, 2.0), Vec3::new(4.0, 5.0, 6.0));
        let union = a.enclose_box(b);
        assert_eq!(union.min, Vec3::new(-1.0, 0.0, 0.0));
        assert_eq!(union.max, Vec3::new(4.0, 5.0, 6.0));
    }

    #[test]
    fn enclose_box_treats_an_empty_box_as_identity() {
        let box_ = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));
        assert_eq!(Aabb::EMPTY.enclose_box(box_), box_);
        assert_eq!(box_.enclose_box(Aabb::EMPTY), box_);
    }

    #[test]
    fn dimensions_report_in_mm() {
        let b = Aabb::from_min_max(Vec3::ZERO, Vec3::new(10.0, 20.0, 30.0));
        let [w, h, d] = b.dimensions_mm();
        assert_eq!(w.as_mm(), 10.0);
        assert_eq!(h.as_mm(), 20.0);
        assert_eq!(d.as_mm(), 30.0);
    }

    #[test]
    fn half_diagonal_of_unit_cube() {
        let b = Aabb::from_min_max(Vec3::ZERO, Vec3::ONE);
        let expected = 0.5_f32 * 3.0_f32.sqrt();
        assert!(
            (b.half_diagonal() - expected).abs() < 1e-5,
            "got {} expected {expected}",
            b.half_diagonal()
        );
    }

    #[test]
    fn half_diagonal_stays_finite_for_large_finite_coordinates() {
        let b = Aabb::from_min_max(Vec3::ZERO, Vec3::splat(1.0e38));
        let diagonal = b.half_diagonal();
        assert!(diagonal.is_finite(), "got {diagonal}");
        let expected = (0.5_f64 * 3.0_f64.sqrt() * 1.0e38) as f32;
        assert!(
            (diagonal - expected).abs() <= expected * 1e-6,
            "got {diagonal}, expected about {expected}"
        );
    }

    #[test]
    fn center_stays_finite_for_large_finite_coordinates() {
        let b = Aabb::from_min_max(Vec3::splat(2e38), Vec3::splat(3e38));
        let center = b.center();
        assert!(center.is_finite(), "got {center:?}");
        assert!((center.x - 2.5e38).abs() < 1e31, "got {center:?}");

        let symmetric = Aabb::from_min_max(Vec3::splat(-3e38), Vec3::splat(3e38));
        assert_eq!(symmetric.center(), Vec3::ZERO);
    }

    #[test]
    fn a_ray_from_outside_enters_at_the_near_face() {
        let box_ = Aabb {
            min: Vec3::new(-1.0, -1.0, -1.0),
            max: Vec3::new(1.0, 1.0, 1.0),
        };
        let hit = box_.ray_entry(Vec3::new(0.0, 0.0, 5.0), -Vec3::Z);
        assert!(hit.is_some(), "a ray aimed at the box should enter it");
        let Some(hit) = hit else { return };
        assert!((hit.z - 1.0).abs() < 1e-5, "entered at {hit:?}");
    }

    #[test]
    fn a_ray_starting_inside_resolves_to_its_own_origin() {
        let box_ = Aabb {
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
        };
        let hit = box_.ray_entry(Vec3::ZERO, Vec3::X);
        assert_eq!(hit, Some(Vec3::ZERO));
    }

    #[test]
    fn a_ray_that_misses_answers_nothing() {
        let box_ = Aabb {
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
        };
        assert!(box_.ray_entry(Vec3::new(5.0, 5.0, 5.0), Vec3::X).is_none());
        assert!(box_.ray_entry(Vec3::new(0.0, 9.0, 0.0), Vec3::X).is_none());
    }

    #[test]
    fn ray_entry_rejects_empty_boxes_and_non_finite_input() {
        let box_ = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));
        let nan_box = Aabb::from_min_max(Vec3::splat(f32::NAN), Vec3::splat(1.0));

        assert!(Aabb::EMPTY.ray_entry(Vec3::ZERO, Vec3::X).is_none());
        assert!(nan_box.ray_entry(Vec3::ZERO, Vec3::X).is_none());
        assert!(
            box_.ray_entry(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::X)
                .is_none()
        );
        assert!(
            box_.ray_entry(Vec3::ZERO, Vec3::new(0.0, f32::INFINITY, 0.0))
                .is_none()
        );
    }

    #[test]
    fn empty_box_has_no_ray_entry() {
        let from_origin = Aabb::EMPTY.ray_entry(Vec3::ZERO, Vec3::new(0.3, 0.5, -0.8));
        assert!(from_origin.is_none());
        let from_elsewhere =
            Aabb::EMPTY.ray_entry(Vec3::new(4.0, -2.0, 7.0), Vec3::new(1.1, 2.2, 3.3));
        assert!(from_elsewhere.is_none());
    }

    #[test]
    fn zero_direction_has_no_ray_entry() {
        let box_ = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));
        assert!(box_.ray_entry(Vec3::ZERO, Vec3::ZERO).is_none());
        assert!(
            box_.ray_entry(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO)
                .is_none()
        );
    }

    #[test]
    fn ray_entry_tracks_a_near_parallel_component_without_leaving_the_box() {
        let box_ = Aabb::from_min_max(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0e8, 1.0));
        let origin = Vec3::new(1.0, 2.3e8, 0.0);
        let direction = Vec3::new(-1.0e-7, -1.0, 0.0).normalize();
        assert!(box_.ray_entry(origin, direction).is_none());
    }

    #[test]
    fn ray_entry_handles_large_finite_coordinates() {
        let box_ = Aabb::from_min_max(Vec3::new(2.0e38, -1.0, -1.0), Vec3::new(3.0e38, 1.0, 1.0));
        let hit = box_
            .ray_entry(Vec3::new(-1.5e38, 0.0, 0.0), Vec3::X)
            .expect("a finite ray crossing the box must enter it");
        assert!(hit.is_finite(), "hit {hit:?}");
        assert!((hit.x - 2.0e38).abs() <= 1.0e31, "hit {hit:?}");
    }
}
