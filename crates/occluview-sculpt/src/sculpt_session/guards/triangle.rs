use glam::DVec3;

use super::*;

/// Squared collapse threshold: a face at or below one percent of its pre-dab
/// area counts as collapsed.
const COLLAPSE_FRACTION_SQUARED: f64 = 1e-4;

#[derive(Clone, Copy)]
pub(super) struct TriangleMeasure {
    pub(super) points: [DVec3; 3],
    pub(super) cross: DVec3,
    pub(super) double_area: f64,
    pub(super) quality: f64,
}

impl TriangleMeasure {
    pub(super) fn new(points: [DVec3; 3]) -> Self {
        let cross = triangle_cross(points);
        let area = cross.length();
        Self {
            points,
            cross,
            double_area: area,
            quality: triangle_quality(points, area),
        }
    }
}

impl SculptSession {
    /// Whether the normal has reversed past 120 degrees against the reference.
    fn winding_reversed(baseline: TriangleMeasure, candidate: TriangleMeasure) -> bool {
        baseline.double_area > 1e-12
            && candidate.cross.dot(baseline.cross)
                < -0.5 * candidate.double_area * baseline.double_area
    }

    /// Whether a face collapsed to a small fraction of its pre-dab area or reversed winding.
    pub(super) fn triangle_flipped(pre: TriangleMeasure, now: TriangleMeasure) -> bool {
        let pre_area_squared = pre.cross.dot(pre.cross);
        let collapsed = pre_area_squared > 1e-24
            && now.cross.dot(now.cross) <= pre_area_squared * COLLAPSE_FRACTION_SQUARED;
        collapsed || Self::winding_reversed(pre, now)
    }

    /// Whether `candidate` may replace `baseline`: doubled area and every edge
    /// above their degeneracy floors, quality at least the lower of the baseline
    /// quality and one percent, and no winding reversal past 120 degrees when the
    /// baseline area is measurable.
    pub fn triangle_final_is_safe(baseline: [DVec3; 3], candidate: [DVec3; 3]) -> bool {
        Self::triangle_final_is_safe_measured(
            TriangleMeasure::new(baseline),
            TriangleMeasure::new(candidate),
        )
    }

    /// [`triangle_final_is_safe`] on precomputed measures.
    fn triangle_final_is_safe_measured(
        baseline: TriangleMeasure,
        candidate: TriangleMeasure,
    ) -> bool {
        if !Self::triangle_shape_is_safe_measured(baseline, candidate) {
            return false;
        }
        if Self::winding_reversed(baseline, candidate) {
            return false;
        }
        true
    }

    /// Area, quality and shortest-edge floors shared by the final-face and editable checks.
    pub(super) fn triangle_shape_is_safe_measured(
        baseline: TriangleMeasure,
        candidate: TriangleMeasure,
    ) -> bool {
        // Quality is a 0..1 fraction, lengths are millimeters, double areas mm^2.
        const MIN_QUALITY: f64 = 0.01;
        const MIN_EDGE_MM: f64 = 1e-6;
        const MIN_DOUBLE_AREA_MM2: f64 = 1e-10;
        if !candidate.double_area.is_finite() || candidate.double_area <= MIN_DOUBLE_AREA_MM2 {
            return false;
        }
        if candidate.quality + 1e-12 < baseline.quality.min(MIN_QUALITY) {
            return false;
        }
        [(0, 1), (1, 2), (2, 0)]
            .into_iter()
            .all(|(a, b)| (candidate.points[b] - candidate.points[a]).length() > MIN_EDGE_MM)
    }

    /// Live Smooth, Relax and Erode use this: a final-safe candidate that does not
    /// worsen area, quality or shortest edge, with the same non-worsening rule for
    /// a baseline that already fails the final-face test; below the draw floor the
    /// candidate must not be smaller than the baseline.
    pub(super) fn triangle_editable_after_move_measured(
        baseline: TriangleMeasure,
        candidate: TriangleMeasure,
    ) -> bool {
        let baseline_is_valid = Self::triangle_final_is_safe_measured(baseline, baseline);
        if baseline_is_valid {
            if !Self::triangle_final_is_safe_measured(baseline, candidate) {
                return false;
            }
        } else {
            let tolerance = area_roundoff_mm2(baseline, candidate);
            let shortest = |measure: TriangleMeasure| {
                [(0, 1), (1, 2), (2, 0)]
                    .into_iter()
                    .map(|(a, b)| (measure.points[b] - measure.points[a]).length())
                    .fold(f64::INFINITY, f64::min)
            };
            if !candidate.double_area.is_finite()
                || candidate.double_area + tolerance < baseline.double_area
                || candidate.quality + 1e-12 < baseline.quality
                || shortest(candidate) + 1e-12 < shortest(baseline)
            {
                return false;
            }
        }
        if candidate.double_area + 1e-18 < LIVE_PAINTABLE_AREA
            && candidate.double_area + 1e-18 < baseline.double_area
        {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_collapsed_below_one_percent_of_its_area_is_flipped() {
        let baseline = TriangleMeasure::new([
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ]);
        let shrunken = TriangleMeasure::new([
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.09, 0.0, 0.0),
            DVec3::new(0.0, 0.09, 0.0),
        ]);
        assert!(SculptSession::triangle_flipped(baseline, shrunken));
    }

    #[test]
    fn a_face_reversed_past_120_degrees_is_not_safe() {
        let baseline = TriangleMeasure::new([
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ]);
        let reversed = TriangleMeasure::new([
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
        ]);
        assert!(SculptSession::triangle_final_is_safe(
            baseline.points,
            baseline.points
        ));
        assert!(!SculptSession::triangle_final_is_safe(
            baseline.points,
            reversed.points
        ));
    }
}
