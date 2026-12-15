//! Shape-preserving implicit smoothing: two bounded membrane solves keep a round
//! form while removing fine detail.

use glam::DVec3;

use super::system::{fair_selection_bounded, selection_is_valid, FairingSolveBounds};
use super::*;
use crate::hash::FxHashMap;

/// Relative residual tolerance for one bounded brush pass.
const BRUSH_TOLERANCE: f64 = 1e-2;

/// Iteration cap for one bounded brush pass.
const BRUSH_SOLVE_STEPS: usize = 48;

/// Two bounded membrane solves combine into one correction; both passes use unit
/// shares; `out` gets moved selected targets in selection order, scaled by weight;
/// `feature_size_mm` detail size in mm; refusal as [`fair_selection`]; zero-weight rows omitted.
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
        // Second-order extrapolation cancels the leading smoothing error.
        let solved = first * 2.0 - second;
        let target = here + (solved - here) * weight;
        if target.is_finite() && (target - here).length() > 1e-15 {
            out.push((vertex, target));
        }
    }
}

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
mod tests;
