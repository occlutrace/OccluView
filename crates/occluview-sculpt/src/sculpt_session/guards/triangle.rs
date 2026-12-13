use super::*;

/// Collapse threshold as a fraction of the facet's pre-dab area, squared. Scan
/// meshes contain legitimately small facets, so no fixed area floor applies.
const COLLAPSE_FRACTION_SQUARED: f64 = 1e-4;

/// Geometry shared by the live safety predicates for one triangle: cross,
/// area (double area, mm squared) and quality, computed once per question.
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
    /// A face has folded once its normal reverses past a -0.5 cosine (120
    /// degrees) against the reference. The per-operation and session-baseline
    /// checks share it.
    fn winding_reversed(baseline: TriangleMeasure, candidate: TriangleMeasure) -> bool {
        baseline.double_area > 1e-12
            && candidate.cross.dot(baseline.cross)
                < -0.5 * candidate.double_area * baseline.double_area
    }

    pub(super) fn triangle_flipped(pre: TriangleMeasure, now: TriangleMeasure) -> bool {
        let pre_area_squared = pre.cross.dot(pre.cross);
        let collapsed = pre_area_squared > 1e-24
            && now.cross.dot(now.cross) <= pre_area_squared * COLLAPSE_FRACTION_SQUARED;
        // A coherent move may rotate a small triangle; a fold needs a collapse
        // or a reversal past 120 degrees.
        collapsed || Self::winding_reversed(pre, now)
    }

    /// May this face be published? Final geometry may differ in size from the
    /// opening tessellation but must keep winding and usable shape. The test uses
    /// no lifetime area or edge ratio, so it cannot resurrect the opening
    /// tessellation. Public so other writers of session geometry can apply the
    /// same law.
    pub fn triangle_final_is_safe(baseline: [DVec3; 3], candidate: [DVec3; 3]) -> bool {
        Self::triangle_final_is_safe_measured(
            TriangleMeasure::new(baseline),
            TriangleMeasure::new(candidate),
        )
    }

    pub(super) fn triangle_final_is_safe_measured(
        baseline: TriangleMeasure,
        candidate: TriangleMeasure,
    ) -> bool {
        if !Self::triangle_shape_is_safe_measured(baseline, candidate) {
            return false;
        }
        if Self::winding_reversed(baseline, candidate) {
            // Unnormalized dots keep near-degenerate crosses from deciding
            // direction.
            return false;
        }
        true
    }

    /// Shape is cumulative; orientation is checked per operation. Clay checks
    /// winding against the pre-dab face while this rule limits the
    /// final shape relative to the session baseline.
    pub(super) fn triangle_shape_is_safe_measured(
        baseline: TriangleMeasure,
        candidate: TriangleMeasure,
    ) -> bool {
        const MIN_QUALITY: f64 = 0.01;
        const MIN_EDGE_MM: f64 = 1e-6;
        const MIN_DOUBLE_AREA_MM2: f64 = 1e-10;
        if !candidate.double_area.is_finite() || candidate.double_area <= MIN_DOUBLE_AREA_MM2 {
            return false;
        }
        // An accepted analytic band may already be below the generic quality
        // floor. Identity Apply must stay valid, and sculpt may improve such a
        // face but not make it worse; ordinary faces keep the absolute floor.
        if candidate.quality + 1e-12 < baseline.quality.min(MIN_QUALITY) {
            return false;
        }
        [(0, 1), (1, 2), (2, 0)]
            .into_iter()
            .all(|(a, b)| (candidate.points[b] - candidate.points[a]).length() > MIN_EDGE_MM)
    }

    /// Live Smooth, Relax and Erode use this predicate: the move must satisfy
    /// the final-face contract against the pre-dab face, and may not shrink a
    /// face below [`LIVE_PAINTABLE_AREA`] when its input area is above that
    /// floor.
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
            // A baseline below the generic floors stays editable when area,
            // quality and shortest edge do not get worse; otherwise rollback can
            // never converge and one sliver dead-zones the connected brush.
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
