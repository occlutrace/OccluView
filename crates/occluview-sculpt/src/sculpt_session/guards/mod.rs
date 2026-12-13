//! Live displacement and triangle safety. Clay, Smooth and Relax commit their
//! field through `guards::layer`; Flatten writes positions directly and has no
//! layer rollback. Cumulative shape, per-operation orientation and the
//! opposing-wall Remove reserve are separate constraints on the same stored f32
//! surface.

use super::*;

mod layer;
mod step;
mod triangle;

/// Waves of the tapered rollback before the layer guard restores the whole dab.
/// The reference stops at 8. More waves give the taper room to settle on a dense
/// patch before the reset throws the footprint away. The taper slope does not
/// depend on this number.
const MAX_ROLLBACK_WAVES: usize = 24;
/// Minimum area a face may keep: a fixed fraction of its parent face or the
/// accepted session surface, never above its pre-dab area. The layer guard and
/// remesh split, collapse and flip all read it.
pub(super) const MIN_SESSION_AREA_RATIO: f64 = 0.15;
/// One-sided GPU draw floor, compared against double area (mm squared). Live
/// Smooth, Relax, Deposit and Erode apply it: a smaller face can disappear
/// until pointer-up.
pub(crate) const LIVE_PAINTABLE_AREA: f64 = 1e-6;
/// Diagnostic threshold for counting an indexed face as edge-on in the live
/// trace. It does not participate in any brush or safety decision.
pub(crate) const EDGE_ON_COS: f64 = 0.15;
/// Per-move approach floor on the current edge, independent of the material
/// coordinates inherited from the opening surface. Remeshing changes edges.
const MIN_NEIGHBOUR_APPROACH_SHARE: f64 = 0.35;

impl SculptSession {
    /// Pre-dab position of a group: the snapshot where stamped this dab,
    /// otherwise the (unmoved) current position.
    pub(super) fn pre_group(&self, group: u32) -> DVec3 {
        if self.snapshot_stamp[group as usize] == self.snapshot_generation {
            let p = self.pre_pos[group as usize];
            DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64)
        } else {
            self.group_v(group)
        }
    }

    /// Clamp an Erode target to its share of the immutable opposing-wall
    /// allowance. Each side receives half the measured material above the
    /// donor's 0.8 mm floor. Improving a point or moving it outward is free.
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

/// Cross products use exact decoded f32 positions. A rigid translation can
/// round their differences by an ulp; do not interpret that as new collapse.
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
