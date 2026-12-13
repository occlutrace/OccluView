//! Live displacement and triangle safety. Clay, Smooth and Relax commit through
//! `guards::layer`; Flatten writes positions directly and has no layer rollback.

use super::*;

mod layer;
mod step;
mod triangle;

/// Waves of the tapered rollback before the layer guard restores the whole dab.
const MAX_ROLLBACK_WAVES: usize = 24;
/// Fraction of its parent face or the session surface a face may keep.
pub(super) const MIN_SESSION_AREA_RATIO: f64 = 0.15;
/// One-sided GPU draw floor, against double area in mm squared.
pub(crate) const LIVE_PAINTABLE_AREA: f64 = 1e-6;
/// Cosine under which the live trace counts a face as edge-on. Diagnostic only.
pub(crate) const EDGE_ON_COS: f64 = 0.15;
/// Per-move approach floor on the current edge.
const MIN_NEIGHBOUR_APPROACH_SHARE: f64 = 0.35;

impl SculptSession {
    /// Pre-dab position of a group: the snapshot where this dab stamped it,
    /// otherwise the current position.
    pub(super) fn pre_group(&self, group: u32) -> DVec3 {
        if self.snapshot_stamp[group as usize] == self.snapshot_generation {
            let p = self.pre_pos[group as usize];
            DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64)
        } else {
            self.group_v(group)
        }
    }

    /// Clamp an Erode target to its share of the opposing-wall allowance.
    /// Improving a point or moving it outward is free.
    pub(super) fn guard_remove_wall(
        &mut self,
        group: u32,
        current: DVec3,
        candidate: DVec3,
    ) -> DVec3 {
        let axis = if let Some(facing) = self.wall_facing {
            self.sheet_push(group, facing)
        } else {
            let mut normal = self.reference_group_n(group).normalize_or_zero();
            let live_normal = self.group_n(group).normalize_or_zero();
            if normal.length() <= 1e-12 {
                return current;
            }
            if live_normal.length() > 1e-12 && normal.dot(live_normal) < 0.0 {
                normal = -normal;
            }
            normal
        };
        if axis.length() <= 1e-12 {
            return current;
        }
        let reference = self.reference_group_v(group);
        let current_support = (current - reference).dot(axis);
        let candidate_support = (candidate - reference).dot(axis);
        if candidate_support >= 0.0 || candidate_support >= current_support {
            return candidate;
        }
        let reserve = (self.reference_group_wall_mm(group) - 0.8) * 0.5;
        let minimum_support = (-reserve.max(0.0)).min(current_support);
        if candidate_support >= minimum_support {
            return candidate;
        }
        let denominator = current_support - candidate_support;
        if !denominator.is_finite() || denominator <= 0.0 {
            return current;
        }
        let fraction = ((current_support - minimum_support) / denominator).clamp(0.0, 1.0);
        current + (candidate - current) * fraction
    }
}

/// Rounding slack for f32 cross products, so a rigid translation is not read as
/// new collapse.
fn area_roundoff_mm2(a: triangle::TriangleMeasure, b: triangle::TriangleMeasure) -> f64 {
    let mut coordinate = 0.0f64;
    let mut edge = 0.0f64;
    for tri in [a, b] {
        for i in 0..3 {
            let p = tri.points[i];
            coordinate = coordinate.max(p.x.abs()).max(p.y.abs()).max(p.z.abs());
            edge = edge.max((p - tri.points[(i + 1) % 3]).length());
        }
    }
    8.0 * f32::EPSILON as f64 * coordinate * edge
}
