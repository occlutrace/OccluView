use std::collections::HashSet;

use glam::{Vec3, Vec4};

use super::MIN_WEIGHT_MAX_RIM;
use crate::cap_support::TakenTriangles;

/// What a cover of part of a rim weighs (Liepa 2003).
#[derive(Copy, Clone)]
struct CoverWeight {
    /// Cosine of the sharpest fold in the cover, between two of its triangles
    /// or between one and the scan triangle across its rim edge: one where
    /// everything goes straight on, minus one where a triangle lies back on
    /// its neighbour.
    straightness: f32,
    /// Cover area in mm²; infinite for a cover that does not exist.
    area: f64,
}

impl CoverWeight {
    const IMPOSSIBLE: Self = Self {
        straightness: f32::NEG_INFINITY,
        area: f64::INFINITY,
    };

    /// Whether this cover is the better one: the one that folds less, and of
    /// two that fold alike the smaller. A cover that does not exist is never
    /// the better one.
    fn beats(self, other: Self) -> bool {
        // Exact equality is expected: the cosine of a cover's sharpest fold is
        // carried up unchanged through every part that holds it.
        #[expect(
            clippy::float_cmp,
            reason = "equal cover straightness arrives by construction"
        )]
        let alike = self.straightness == other.straightness;
        self.straightness > other.straightness || (alike && self.area < other.area)
    }
}

/// The triangle across an edge, as a fold is taken against it: its unit
/// normal with a zero behind it, or all zeros and a one where there is no
/// triangle. The dot product with a triangle's doubled area vector and its
/// length behind it is then that length times the cosine of the fold, and
/// that length times one where nothing folds.
fn fold_frame(normal: Vec3) -> Vec4 {
    if normal == Vec3::ZERO {
        Vec4::W
    } else {
        normal.extend(0.0)
    }
}

/// The best covers of every part of a rim, `W[i][j]` at `i * n + j`, and the
/// triangle each puts on the edge between its two end points.
#[derive(Clone)]
struct CoverTable {
    straightness: Vec<f32>,
    area: Vec<f64>,
    across: Vec<Vec4>,
}

impl CoverTable {
    /// Initial table: every cell is one uncovered edge with nothing across.
    fn edges(cells: usize) -> Self {
        Self {
            straightness: vec![1.0; cells],
            area: vec![0.0; cells],
            across: vec![Vec4::W; cells],
        }
    }

    fn set(&mut self, cell: usize, cover: CoverWeight, across: Vec4) {
        self.straightness[cell] = cover.straightness;
        self.area[cell] = cover.area;
        self.across[cell] = across;
    }
}

/// Triangulate rim `points` (ring order) at minimum weight, using none of
/// `taken`. `rim_index` gives each point's index in the caller's rim space;
/// `edges[i]` is the unit normal across the edge from point `i` to the next,
/// zero when unknown; index `n - 1` closes the ring. Returns local-index
/// triangles in the watertight winding convention `[i, j, k]` with
/// `i < k < j`, matching the ear-clip's reversed-rim-edge emit order, or
/// `None` when the rim is out of range or degenerate, or no cover avoids
/// `taken`.
pub(super) fn min_weight_triangulation(
    points: &[Vec3],
    rim_index: &[usize],
    taken: &TakenTriangles,
    edges: &[Vec3],
) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    if !(3..=MIN_WEIGHT_MAX_RIM).contains(&n) {
        return None;
    }
    let edge = |from: usize| -> Vec4 { edges.get(from).map_or(Vec4::W, |&edge| fold_frame(edge)) };
    // The points of taken triangles: only a triangle on three of them needs
    // looking up.
    let in_taken: Vec<bool> = {
        let corners: HashSet<usize> = taken.iter().flatten().copied().collect();
        rim_index
            .iter()
            .map(|index| corners.contains(index))
            .collect()
    };

    // W[i][j], j > i, kept twice, by row and by column, so the inner loop
    // reads both of its operands in step: `W[i][k]` along row `i` and
    // `W[k][j]` along column `j`.
    let mut by_row = CoverTable::edges(n * n);
    for i in 0..(n - 1) {
        by_row.across[i * n + i + 1] = edge(i);
    }
    let mut by_column = by_row.clone();
    for i in 0..(n - 1) {
        by_column.across[(i + 1) * n + i] = by_row.across[i * n + i + 1];
    }
    let mut split = vec![0_usize; n * n];
    // The last point and the first close the polygon: the triangle on that
    // edge folds against whatever lies across it.
    let closing = edge(n - 1);
    for gap in 2..n {
        for i in 0..(n - gap) {
            let j = i + gap;
            let chord = points[j] - points[i];
            let on_taken = in_taken[i] && in_taken[j];
            let (row, column) = (i * n, j * n);
            let mut best = CoverWeight::IMPOSSIBLE;
            // The winner's doubled area vector, in the winding it is emitted
            // with, `[i, j, k]`.
            let mut best_doubled = Vec3::ZERO;
            let mut best_k = 0;
            for k in (i + 1)..j {
                let (left, right) = (by_row.area[row + k], by_column.area[column + k]);
                if !(left.is_finite() && right.is_finite()) {
                    continue;
                }
                if on_taken && in_taken[k] {
                    let mut triple = [rim_index[i], rim_index[k], rim_index[j]];
                    triple.sort_unstable();
                    if taken.contains(&triple) {
                        continue;
                    }
                }
                let doubled = chord.cross(points[k] - points[i]);
                let length = doubled.length();
                // The triangle's own folds, each times `length`; a triangle
                // with no area folds nowhere.
                let facing = doubled.extend(length);
                let mut fold = facing
                    .dot(by_row.across[row + k])
                    .min(facing.dot(by_column.across[column + k]));
                if gap == n - 1 {
                    fold = fold.min(facing.dot(closing));
                }
                let below = by_row.straightness[row + k].min(by_column.straightness[column + k]);
                let candidate = CoverWeight {
                    straightness: if fold >= below * length {
                        below
                    } else {
                        fold / length
                    },
                    area: left + right + f64::from(length) * 0.5,
                };
                if candidate.beats(best) {
                    best = candidate;
                    best_doubled = doubled;
                    best_k = k;
                }
            }
            let across = fold_frame(best_doubled.normalize_or_zero());
            by_row.set(row + j, best, across);
            by_column.set(column + i, best, across);
            split[row + j] = best_k;
        }
    }
    // A complete cover must have positive area, even when an indexed seam
    // requires individual zero-area connector faces.
    let whole = by_row.area[n - 1];
    if !whole.is_finite() || whole <= 0.0 {
        return None;
    }

    // Reconstruct with an explicit stack (no recursion in the kernel).
    let mut triangles = Vec::with_capacity(n - 2);
    let mut stack = vec![(0_usize, n - 1)];
    while let Some((i, j)) = stack.pop() {
        if j - i < 2 {
            continue;
        }
        let k = split[i * n + j];
        // Watertight winding: [i, j, k] contains the reversed rim edges
        // (k -> i when k = i + 1, j -> k when j = k + 1), the twin of the
        // surrounding faces' directed boundary edges.
        triangles.push([i, j, k]);
        stack.push((i, k));
        stack.push((k, j));
    }
    if triangles.len() != n - 2 {
        return None;
    }
    Some(triangles)
}
