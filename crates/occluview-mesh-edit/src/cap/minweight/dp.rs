//! Dynamic program for minimum-weight cap triangulation over rim arcs.

use std::collections::HashSet;

use glam::{Vec3, Vec4};

use super::MIN_WEIGHT_MAX_RIM;
use crate::cap::support::TakenTriangles;

#[derive(Copy, Clone)]
struct CoverWeight {
    straightness: f32,
    area: f64,
}

impl CoverWeight {
    const IMPOSSIBLE: Self = Self {
        straightness: f32::NEG_INFINITY,
        area: f64::INFINITY,
    };

    fn beats(self, other: Self) -> bool {
        #[expect(clippy::float_cmp, reason = "equal straightness is the tie condition")]
        let alike = self.straightness == other.straightness;
        self.straightness > other.straightness || (alike && self.area < other.area)
    }
}

fn fold_frame(normal: Vec3) -> Vec4 {
    if normal == Vec3::ZERO {
        Vec4::W
    } else {
        normal.extend(0.0)
    }
}

#[derive(Clone)]
struct CoverTable {
    straightness: Vec<f32>,
    area: Vec<f64>,
    across: Vec<Vec4>,
}

impl CoverTable {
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

struct CoverState {
    in_taken: Vec<bool>,
    by_row: CoverTable,
    by_column: CoverTable,
    split: Vec<usize>,
    closing: Vec4,
}

fn build_cover_state(
    n: usize,
    rim_index: &[usize],
    taken: &TakenTriangles,
    edges: &[Vec3],
) -> CoverState {
    let edge = |from: usize| -> Vec4 { edges.get(from).map_or(Vec4::W, |&edge| fold_frame(edge)) };
    let in_taken: Vec<bool> = {
        let corners: HashSet<usize> = taken.iter().flatten().copied().collect();
        rim_index
            .iter()
            .map(|index| corners.contains(index))
            .collect()
    };

    let mut by_row = CoverTable::edges(n * n);
    for i in 0..(n - 1) {
        by_row.across[i * n + i + 1] = edge(i);
    }
    let mut by_column = by_row.clone();
    for i in 0..(n - 1) {
        by_column.across[(i + 1) * n + i] = by_row.across[i * n + i + 1];
    }
    let split = vec![0_usize; n * n];
    let closing = edge(n - 1);
    CoverState {
        in_taken,
        by_row,
        by_column,
        split,
        closing,
    }
}

/// Minimum-weight triangulation of rim `points` avoiding `taken`, as `[i, j, k]`
/// with `i < k < j`. Returns `None` outside `3..=MIN_WEIGHT_MAX_RIM`.
pub(crate) fn min_weight_triangulation(
    points: &[Vec3],
    rim_index: &[usize],
    taken: &TakenTriangles,
    edges: &[Vec3],
) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    if !(3..=MIN_WEIGHT_MAX_RIM).contains(&n) {
        return None;
    }
    let mut state = build_cover_state(n, rim_index, taken, edges);
    for gap in 2..n {
        for i in 0..(n - gap) {
            let j = i + gap;
            let chord = points[j] - points[i];
            let on_taken = state.in_taken[i] && state.in_taken[j];
            let (row, column) = (i * n, j * n);
            let mut best = CoverWeight::IMPOSSIBLE;
            let mut best_doubled = Vec3::ZERO;
            let mut best_k = 0;
            for k in (i + 1)..j {
                let (left, right) = (state.by_row.area[row + k], state.by_column.area[column + k]);
                if !(left.is_finite() && right.is_finite()) {
                    continue;
                }
                if on_taken && state.in_taken[k] {
                    let mut triple = [rim_index[i], rim_index[k], rim_index[j]];
                    triple.sort_unstable();
                    if taken.contains(&triple) {
                        continue;
                    }
                }
                let doubled = chord.cross(points[k] - points[i]);
                let length = doubled.length();
                let facing = doubled.extend(length);
                let mut fold = facing
                    .dot(state.by_row.across[row + k])
                    .min(facing.dot(state.by_column.across[column + k]));
                if gap == n - 1 {
                    fold = fold.min(facing.dot(state.closing));
                }
                let below = state.by_row.straightness[row + k]
                    .min(state.by_column.straightness[column + k]);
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
            state.by_row.set(row + j, best, across);
            state.by_column.set(column + i, best, across);
            state.split[row + j] = best_k;
        }
    }
    let whole = state.by_row.area[n - 1];
    if !whole.is_finite() || whole <= 0.0 {
        return None;
    }
    reconstruct_triangulation(&state.split, n)
}

fn reconstruct_triangulation(split: &[usize], n: usize) -> Option<Vec<[usize; 3]>> {
    // Explicit stack avoids recursion on large rims.
    let mut triangles = Vec::with_capacity(n - 2);
    let mut stack = vec![(0_usize, n - 1)];
    while let Some((i, j)) = stack.pop() {
        if j - i < 2 {
            continue;
        }
        let k = split[i * n + j];
        triangles.push([i, j, k]);
        stack.push((i, k));
        stack.push((k, j));
    }
    if triangles.len() != n - 2 {
        return None;
    }
    Some(triangles)
}
