use glam::{DVec3, Vec3};

/// Two non-adjacent rim segments closer than this fraction of the shorter edge count as
/// contact.
const RIM_PROXIMITY_FRACTION: f64 = 1e-3;

/// Pair comparisons one rim test may spend; exhaustion counts as not simple.
const RIM_SIMPLICITY_PAIR_BUDGET: u64 = 200_000_000;

/// Whether the closed polyline has no crossing or mid-segment contact; fewer than four
/// points are simple. Two non-adjacent segments closer than `RIM_PROXIMITY_FRACTION` of the
/// shorter edge fail unless they share an endpoint; `RIM_SIMPLICITY_PAIR_BUDGET` pairs bound
/// the work and exhaustion reports not simple.
pub(crate) fn rim_is_simple_3d(points: &[Vec3]) -> bool {
    let n = points.len();
    if n < 4 {
        return true;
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
            // Adjacent segments share an endpoint; the last wraps to segment 0.
            if i == 0 && j == n - 1 {
                continue;
            }
            if pairs_left == 0 {
                return false;
            }
            pairs_left -= 1;
            let (b0, b1) = (points[j], points[(j + 1) % n]);
            let local_scale = edge_len[i].min(edge_len[j]);
            let threshold = local_scale * RIM_PROXIMITY_FRACTION;
            if segment_distance(a0, a1, b0, b1) < threshold {
                // Coincident endpoints are seam data; only mid-segment contact is damage.
                let endpoint_touch = a0 == b0 || a0 == b1 || a1 == b0 || a1 == b1;
                if !endpoint_touch {
                    return false;
                }
            }
        }
    }
    true
}

/// Shortest distance between segments `a0..a1` and `b0..b1`.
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

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::MAX_RIM_EDGES_HIERARCHICAL;

    #[test]
    fn simplicity_budget_covers_the_hierarchical_rim_ceiling() {
        let n = MAX_RIM_EDGES_HIERARCHICAL as u64;
        assert!((n - 1) * (n - 2) / 2 - 1 <= RIM_SIMPLICITY_PAIR_BUDGET);
    }

    #[test]
    fn rim_simplicity_is_scale_independent() {
        let crossed = [
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(-1.0, 1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
        ];
        let square = [crossed[0], crossed[3], crossed[1], crossed[2]];
        for scale in [1.0e-20_f32, 1.0e-10, 1.0e-4, 1.0, 1.0e20] {
            assert!(rim_is_simple_3d(&square.map(|point| point * scale)));
            assert!(
                !rim_is_simple_3d(&crossed.map(|point| point * scale)),
                "a crossing remains damage at scale {scale}"
            );
        }
    }

    #[test]
    fn rim_simplicity_passes_simple_wiggles_and_catches_crossings() {
        let n = 60;
        let wiggly: Vec<Vec3> = (0..n)
            .map(|k| {
                let t = (k as f32 + 0.45 * (k as f32).sin()) / n as f32;
                let a = t * std::f32::consts::TAU;
                let r = 10.0 + 1.5 * (a * 4.0).sin();
                Vec3::new(r * a.cos(), r * a.sin(), 1.2 * (a * 3.0).cos())
            })
            .collect();
        assert!(
            rim_is_simple_3d(&wiggly),
            "a wiggly rim with non-uniform edges must stay simple"
        );

        let crossing = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        assert!(
            !rim_is_simple_3d(&crossing),
            "a real self-crossing must still be refused"
        );
    }
}
