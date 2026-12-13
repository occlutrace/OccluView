use glam::{DVec3, Vec3};

/// Relative proximity threshold for non-adjacent rim segments. Scaling by the
/// local pair avoids rejecting short seam edges near long segments.
const RIM_PROXIMITY_FRACTION: f64 = 1e-3;

/// Pair comparisons one simplicity test may spend. The test is O(n^2), about
/// 2·10^8 pairs at the 20 000-edge ceiling, so it is budgeted; an exhausted
/// budget refuses the rim, keeping the outcome deterministic.
const RIM_SIMPLICITY_PAIR_BUDGET: u64 = 20_000_000;

/// Whether the 3D rim polyline is simple. Curved but simple rims use the
/// minimum-weight fallback; self-crossing rims remain rejected. O(n²) in pair
/// count, bounded by [`RIM_SIMPLICITY_PAIR_BUDGET`].
pub(crate) fn rim_is_simple_3d(points: &[Vec3]) -> bool {
    let n = points.len();
    if n < 4 {
        return true; // Triangles cannot self-cross.
    }
    let points: Vec<DVec3> = points.iter().map(|point| point.as_dvec3()).collect();
    let edge_len: Vec<f64> = (0..n)
        .map(|index| (points[(index + 1) % n] - points[index]).length())
        .collect();
    if edge_len.iter().any(|len| !len.is_finite()) {
        return false;
    }

    let mut pairs_left = RIM_SIMPLICITY_PAIR_BUDGET;
    for i in 0..n {
        let (a0, a1) = (points[i], points[(i + 1) % n]);
        for j in (i + 2)..n {
            // Skip segments adjacent to segment i (they share an endpoint);
            // (n - 1, 0) wraps around to touch segment 0.
            if i == 0 && j == n - 1 {
                continue;
            }
            // Refuse rather than stretch: an unbudgeted quadratic scan on a
            // 20 000-edge rim is ~2·10^8 closest-point evaluations.
            if pairs_left == 0 {
                return false;
            }
            pairs_left -= 1;
            let (b0, b1) = (points[j], points[(j + 1) % n]);
            // Local tube: proportional to the smaller of the two edges, so the
            // radius never dwarfs a tiny seam edge sitting near a long one.
            let local_scale = edge_len[i].min(edge_len[j]);
            let threshold = local_scale * RIM_PROXIMITY_FRACTION;
            if segment_distance(a0, a1, b0, b1) < threshold {
                // Exactly coincident endpoints are seam data (dental formats
                // duplicate positions with distinct indices on purpose), not
                // a crossing: only a mid-segment contact is damage.
                let endpoint_touch = a0 == b0 || a0 == b1 || a1 == b0 || a1 == b1;
                if !endpoint_touch {
                    return false;
                }
            }
        }
    }
    true
}

/// Minimum distance between segments `a0..a1` and `b0..b1` (clamped
/// closest-point form, Ericson "Real-Time Collision Detection" §5.1.9).
fn segment_distance(a0: DVec3, a1: DVec3, b0: DVec3, b1: DVec3) -> f64 {
    let dir_a = a1 - a0;
    let dir_b = b1 - b0;
    let offset = a0 - b0;
    let len_a = dir_a.length_squared();
    let len_b = dir_b.length_squared();
    let proj_b = dir_b.dot(offset);
    let (param_a, param_b) = if len_a == 0.0 && len_b == 0.0 {
        (0.0, 0.0)
    } else if len_a == 0.0 {
        (0.0, (proj_b / len_b).clamp(0.0, 1.0))
    } else {
        let proj_a = dir_a.dot(offset);
        if len_b == 0.0 {
            ((-proj_a / len_a).clamp(0.0, 1.0), 0.0)
        } else {
            let dot_dirs = dir_a.dot(dir_b);
            let denom = len_a * len_b - dot_dirs * dot_dirs;
            let param_a = if denom > f64::EPSILON * len_a * len_b {
                ((dot_dirs * proj_b - proj_a * len_b) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let param_b_raw = (dot_dirs * param_a + proj_b) / len_b;
            // Re-clamp the first parameter against the clamped second.
            if param_b_raw < 0.0 {
                ((-proj_a / len_a).clamp(0.0, 1.0), 0.0)
            } else if param_b_raw > 1.0 {
                (((dot_dirs - proj_a) / len_a).clamp(0.0, 1.0), 1.0)
            } else {
                (param_a, param_b_raw)
            }
        }
    };
    ((a0 + dir_a * param_a) - (b0 + dir_b * param_b)).length()
}
