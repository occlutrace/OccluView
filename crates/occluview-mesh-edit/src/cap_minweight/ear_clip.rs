use crate::cap_support::TakenTriangles;
use glam::Vec3;

/// An ear is a needle, with no side for a fold, when its shortest altitude is
/// under this fraction of its longest edge. Same threshold as the cut-line
/// healing's `holes_cleanup::NEEDLE_ALTITUDE_FRACTION`.
const EAR_NEEDLE_FRACTION: f32 = 0.02;

/// A rim being clipped: the points still on it, as a ring, and what lies
/// across the edge from each to the next.
pub(super) struct EarRing {
    prev: Vec<usize>,
    next: Vec<usize>,
    /// Unit normal of the triangle across the edge from a point to the next:
    /// the scan's, or an ear's once one was clipped there. Zero for none.
    pub(super) across: Vec<Vec3>,
    pub(super) alive: Vec<bool>,
    len: usize,
}

impl EarRing {
    pub(super) fn new(across: Vec<Vec3>) -> Self {
        let n = across.len();
        Self {
            prev: (0..n).map(|point| (point + n - 1) % n).collect(),
            next: (0..n).map(|point| (point + 1) % n).collect(),
            across,
            alive: vec![true; n],
            len: n,
        }
    }

    /// The ear at `point`, in the winding it is emitted with, its doubled
    /// area vector, and how well it goes on from the triangles across its two
    /// rim edges: the cosine of the sharper of the two folds. `None` for a
    /// needle.
    fn ear(&self, points: &[Vec3], point: usize) -> Option<([usize; 3], Vec3, f32)> {
        let (before, after) = (self.prev[point], self.next[point]);
        let chord = points[after] - points[before];
        let (to_point, from_point) = (
            points[point] - points[before],
            points[after] - points[point],
        );
        let doubled = chord.cross(to_point);
        let longest = chord
            .length_squared()
            .max(to_point.length_squared())
            .max(from_point.length_squared());
        let length = doubled.length();
        // `altitude / longest edge`, with the altitude on the longest edge; a
        // length that is not a number is no ear either.
        let has_a_side = length > EAR_NEEDLE_FRACTION * longest;
        if !has_a_side {
            return None;
        }
        let unit = doubled / length;
        let fold = |across: Vec3| {
            if across == Vec3::ZERO {
                1.0
            } else {
                unit.dot(across)
            }
        };
        let straightness = fold(self.across[before]).min(fold(self.across[point]));
        Some(([before, after, point], doubled, straightness))
    }

    /// Clip the ear at `point`: the edge it leaves has the ear across it.
    fn clip(&mut self, point: usize, doubled: Vec3) {
        let (before, after) = (self.prev[point], self.next[point]);
        self.next[before] = after;
        self.prev[after] = before;
        self.across[before] = doubled.normalize_or_zero();
        self.alive[point] = false;
        self.len -= 1;
    }
}

/// Clip ears off `ring` until `target` points remain, or no point has a
/// worthwhile ear, appending the ear triangles to `triangles`. An ear is
/// clipped only if it does not fold back over the scan or an earlier ear; each
/// round clips the straightest ears first, never two neighbours at once.
pub(super) fn clip_ears(
    points: &[Vec3],
    ring: &mut EarRing,
    taken: &TakenTriangles,
    target: usize,
    triangles: &mut Vec<[usize; 3]>,
) {
    let target = target.max(3);
    let mut touched = vec![usize::MAX; points.len()];
    let mut round = 0_usize;
    while ring.len > target {
        // Every ear on the ring, the straightest and then the smallest first.
        let mut ears: Vec<(f32, f32, usize)> = (0..points.len())
            .filter(|&point| ring.alive[point])
            .filter_map(|point| {
                let (ear, doubled, straightness) = ring.ear(points, point)?;
                let mut triple = ear;
                triple.sort_unstable();
                (straightness >= 0.0 && !taken.contains(&triple))
                    .then(|| (straightness, doubled.length_squared(), point))
            })
            .collect();
        ears.sort_unstable_by(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then(left.1.total_cmp(&right.1))
                .then(left.2.cmp(&right.2))
        });
        let before = ring.len;
        for (_, _, point) in ears {
            if ring.len <= target {
                break;
            }
            let (prev, next) = (ring.prev[point], ring.next[point]);
            if [prev, point, next]
                .iter()
                .any(|&near| touched[near] == round)
            {
                continue;
            }
            let Some((ear, doubled, _)) = ring.ear(points, point) else {
                continue;
            };
            triangles.push(ear);
            ring.clip(point, doubled);
            touched[prev] = round;
            touched[next] = round;
        }
        if ring.len == before {
            break;
        }
        round += 1;
    }
}
