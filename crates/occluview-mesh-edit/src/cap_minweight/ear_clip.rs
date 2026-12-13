use crate::cap_support::TakenTriangles;
use glam::Vec3;

/// An ear whose shortest altitude is under this fraction of its longest edge is
/// a needle.
const EAR_NEEDLE_FRACTION: f32 = 0.02;

/// A rim being clipped: the live points as a ring, and the triangle across each
/// edge.
pub(super) struct EarRing {
    prev: Vec<usize>,
    next: Vec<usize>,
    /// Unit normal of the triangle across the edge to the next point; zero for
    /// none.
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

    /// The ear at `point`: its winding, doubled area vector, and the cosine of
    /// the sharper fold against the triangles across its rim edges. `None` for a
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
        // Altitude over the longest edge; a NaN length is no ear either.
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

    /// Clip the ear at `point`; the edge it leaves carries the ear across it.
    fn clip(&mut self, point: usize, doubled: Vec3) {
        let (before, after) = (self.prev[point], self.next[point]);
        self.next[before] = after;
        self.prev[after] = before;
        self.across[before] = doubled.normalize_or_zero();
        self.alive[point] = false;
        self.len -= 1;
    }
}

/// Clip ears off `ring` until `target` points remain, appending them to
/// `triangles`. Only ears that do not fold back over the scan or an earlier ear
/// are clipped.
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
