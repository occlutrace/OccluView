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
    // Re-normalizing a direction already unit to f32 precision moves it by an ulp, which is
    // enough to miss a border hit the triangle test accepts; keep such directions unchanged.
    let unit_length = f64::from(scale) * f64::from(length);
    if (unit_length - 1.0).abs() <= 4.0 * f64::from(f32::EPSILON) {
        return Some(direction);
    }
    let normalized = scaled / length;
    normalized.is_finite().then_some(normalized)
}

#[cfg(test)]
mod tests;
