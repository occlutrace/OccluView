//! Shape-preserving implicit smoothing: two bounded membrane solves combined so
//! a round form keeps its shape while the bumps below the scale go. Each solve
//! keeps input selection order and starts at the current surface.

use glam::DVec3;

use super::system::selection_is_valid;
use super::*;
use crate::hash::FxHashMap;

/// Residual share each solve stops at. A brush step applies a share of the
/// filtered surface; the next step solves again from that surface.
const BRUSH_TOLERANCE: f64 = 1e-2;
/// Bound the work spent on each solve. Remaining correction is picked up by
/// later calls, which start from the latest live surface.
const BRUSH_SOLVE_STEPS: usize = 48;

/// Two bounded cold solves combined into one shape-preserving correction;
/// `out` receives `(vertex, target)` for every vertex that moves.
pub fn fair_selection_preserving<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    feature_size_mm: f64,
    scratch: &mut FairingScratch,
    out: &mut Vec<(u32, DVec3)>,
) {
    out.clear();
    if !selection_is_valid(surface, selection) {
        return;
    }
    let mask: Vec<(u32, f64)> = selection
        .iter()
        .map(|&(vertex, weight)| (vertex, if weight > 0.0 { 1.0 } else { 0.0 }))
        .collect();
    let first_pass = fair_selection_bounded(
        surface,
        &mask,
        feature_size_mm,
        scratch,
        FairingSolveBounds {
            tolerance: BRUSH_TOLERANCE,
            steps: BRUSH_SOLVE_STEPS,
        },
    );
    if first_pass.is_empty() {
        return;
    }
    let smoothed = SmoothedSurface {
        surface,
        moved: first_pass.iter().copied().collect(),
    };
    let second_pass = fair_selection_bounded(
        &smoothed,
        &mask,
        feature_size_mm,
        scratch,
        FairingSolveBounds {
            tolerance: BRUSH_TOLERANCE,
            steps: BRUSH_SOLVE_STEPS,
        },
    );
    let twice: FxHashMap<u32, DVec3> = second_pass.into_iter().collect();
    for &(vertex, weight) in selection {
        if !(weight > 0.0) {
            continue;
        }
        let here = surface.position(vertex);
        let first = smoothed.position(vertex);
        let second = twice.get(&vertex).copied().unwrap_or(first);
        // Second-order extrapolation: `2 f1 - f2` cancels the leading
        // smoothing error.
        let solved = first * 2.0 - second;
        let target = here + (solved - here) * weight;
        if target.is_finite() && (target - here).length() > 1e-15 {
            out.push((vertex, target));
        }
    }
}

/// The surface with the first solve's positions in place of the live ones.
struct SmoothedSurface<'a, S: FairingSurface + ?Sized> {
    surface: &'a S,
    moved: FxHashMap<u32, DVec3>,
}

impl<S: FairingSurface + ?Sized> FairingSurface for SmoothedSurface<'_, S> {
    fn vertex_count(&self) -> usize {
        self.surface.vertex_count()
    }

    fn position(&self, vertex: u32) -> DVec3 {
        self.moved
            .get(&vertex)
            .copied()
            .unwrap_or_else(|| self.surface.position(vertex))
    }

    fn vertex_area(&self, vertex: u32) -> f64 {
        self.surface.vertex_area(vertex)
    }

    fn neighbors(&self, vertex: u32) -> &[u32] {
        self.surface.neighbors(vertex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Cusp;

    impl FairingSurface for Cusp {
        fn vertex_count(&self) -> usize {
            3
        }

        fn position(&self, vertex: u32) -> DVec3 {
            match vertex {
                0 => -DVec3::X,
                1 => DVec3::Z,
                _ => DVec3::X,
            }
        }

        fn vertex_area(&self, _vertex: u32) -> f64 {
            1.0
        }

        fn neighbors(&self, vertex: u32) -> &[u32] {
            match vertex {
                0 | 2 => &[1],
                _ => &[0, 2],
            }
        }
    }

    #[test]
    fn preserving_fairing_refuses_invalid_weights_like_general_fairing() {
        let surface = Cusp;
        let mut scratch = FairingScratch::default();
        let mut out = Vec::new();
        fair_selection_preserving(
            &surface,
            &[(0, 0.0), (1, 1.0), (2, 0.0)],
            1.0,
            &mut scratch,
            &mut out,
        );
        assert!(!out.is_empty(), "the cusp must respond to valid smoothing");
        for weight in [1.5, -0.5, f64::NAN, f64::INFINITY] {
            let selection = [(0, 1.0), (1, weight), (2, 0.0)];
            fair_selection(&surface, &selection, 1.0, &mut scratch, &mut out);
            assert!(out.is_empty());
            fair_selection_preserving(&surface, &selection, 1.0, &mut scratch, &mut out);
            assert!(
                out.is_empty(),
                "invalid weight {weight} must refuse the selection"
            );
        }
    }
}
