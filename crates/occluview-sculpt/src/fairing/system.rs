//! Fairing system assembly, selection validation, scratch reuse, and ordered solves.

use std::ops::{Add, AddAssign, Mul, Sub, SubAssign};

use glam::DVec3;

use super::job::FairingJob;
use super::{MAX_SOLVE_STEPS, MIN_VERTEX_AREA_MM2, SMOOTH_SCALE_FRACTION};
use crate::hash::FxHashSet;

/// One unknown of the solve: a position, or the height of a surface whose positions all lie on
/// the x axis. A height solve does the same arithmetic on the same bits as a position solve of
/// such a surface, on a third of the memory.
pub(super) trait Unknown:
    Copy
    + Send
    + Sync
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<f64, Output = Self>
    + AddAssign
    + SubAssign
{
    const ZERO: Self;
    fn of(position: DVec3) -> Self;
    fn position(self) -> DVec3;
    fn inner(self, other: Self) -> f64;
    fn norm(self) -> f64;
}

impl Unknown for DVec3 {
    const ZERO: Self = DVec3::ZERO;
    fn of(position: DVec3) -> Self {
        position
    }
    fn position(self) -> DVec3 {
        self
    }
    fn inner(self, other: Self) -> f64 {
        self.dot(other)
    }
    fn norm(self) -> f64 {
        self.length()
    }
}

impl Unknown for f64 {
    const ZERO: Self = 0.0;
    fn of(position: DVec3) -> Self {
        position.x
    }
    fn position(self) -> DVec3 {
        DVec3::new(self, 0.0, 0.0)
    }
    fn inner(self, other: Self) -> f64 {
        self * other
    }
    fn norm(self) -> f64 {
        self.abs()
    }
}

/// Smoothing scale in millimeters for a brush radius; `strength` has no effect.
pub fn smoothing_scale_mm(radius_mm: f64, _strength: f64) -> f64 {
    radius_mm * SMOOTH_SCALE_FRACTION
}

/// Surface geometry the fairing solve reads; indices are below `vertex_count`.
pub trait FairingSurface {
    /// Vertex count; every vertex id passed to the other methods is below it.
    fn vertex_count(&self) -> usize;
    /// Vertex position in millimeters.
    fn position(&self, vertex: u32) -> DVec3;
    /// Area in mm²; the solve floors it before using it as the mass diagonal.
    fn vertex_area(&self, vertex: u32) -> f64;
    /// One-ring neighbor indices of `vertex`, each below `vertex_count`, unique and reciprocal.
    fn neighbors(&self, vertex: u32) -> &[u32];
    /// Weight of the edge from `vertex` to `neighbors(vertex)[slot]`; symmetric and non-negative.
    fn neighbor_weight(&self, _vertex: u32, _slot: usize) -> f64 {
        1.0
    }
}

/// Reusable buffers for repeated fairing solves; a full solve warm-starts when
/// `feature_size_mm` matches bit for bit.
#[derive(Default)]
pub struct FairingScratch {
    slot_of: Vec<u32>,
    touched: Vec<u32>,
    pub(super) warm_feature_size_mm: Option<f64>,
    pub(super) warm_start: Vec<(u32, DVec3)>,
    pub(super) recycled: Option<FairingSystem>,
}

impl FairingScratch {
    /// Drop the previous solve's guess before a fresh geometric problem.
    pub(crate) fn clear_warm_start(&mut self) {
        self.warm_feature_size_mm = None;
        self.warm_start.clear();
    }
}

#[derive(Default)]
pub(super) struct FairingSystem {
    row_start: Vec<u32>,
    column: Vec<u32>,
    weight: Vec<f64>,
    pub(super) position: Vec<DVec3>,
    pub(super) free: Vec<bool>,
    mass: Vec<f64>,
    pub(super) free_row: Vec<u32>,
}

pub(super) struct FreeOperator {
    pub(super) row_start: Vec<usize>,
    pub(super) column: Vec<usize>,
    pub(super) weight: Vec<f64>,
}

impl FreeOperator {
    pub(super) fn new(system: &FairingSystem, time: f64) -> Self {
        let mut operator = Self {
            row_start: vec![0],
            column: Vec::with_capacity(system.column.len()),
            weight: Vec::with_capacity(system.weight.len()),
        };
        for row in 0..system.free.len() {
            if !system.free[row] {
                continue;
            }
            for entry in system.row_start[row] as usize..system.row_start[row + 1] as usize {
                let column = system.free_row[system.column[entry] as usize];
                if column != u32::MAX {
                    operator.column.push(column as usize);
                    operator.weight.push(time * system.weight[entry]);
                }
            }
            operator.row_start.push(operator.column.len());
        }
        operator
    }

    pub(super) fn multiply<V: Unknown>(&self, diagonal: &[f64], x: &[V], out: &mut Vec<V>) {
        out.resize(diagonal.len(), V::ZERO);
        #[cfg(feature = "parallel")]
        if diagonal.len() >= crate::sculpt_session::PAR_FLOOR {
            use rayon::prelude::*;
            out.par_iter_mut().enumerate().for_each(|(row, value)| {
                *value = self.multiply_row(diagonal, x, row);
            });
            return;
        }
        for (row, value) in out.iter_mut().enumerate() {
            *value = self.multiply_row(diagonal, x, row);
        }
    }

    fn multiply_row<V: Unknown>(&self, diagonal: &[f64], x: &[V], row: usize) -> V {
        let mut sum = V::ZERO;
        for entry in self.row_start[row]..self.row_start[row + 1] {
            sum += x[self.column[entry]] * self.weight[entry];
        }
        (x[row] * diagonal[row]) - sum
    }
}

impl FairingSystem {
    pub(super) fn right_hand_side(&self, time: f64) -> (Vec<DVec3>, Vec<f64>) {
        let mut b = Vec::new();
        let mut diagonal = Vec::new();
        for row in 0..self.free.len() {
            if !self.free[row] {
                continue;
            }
            let start = self.row_start[row] as usize;
            let end = self.row_start[row + 1] as usize;
            let mut value = self.position[row] * self.mass[row];
            let mut own = self.mass[row];
            for entry in start..end {
                let w = self.weight[entry];
                own += time * w;
                let column = self.column[entry] as usize;
                if self.free_row[column] == u32::MAX {
                    value += self.position[column] * (time * w);
                }
            }
            b.push(value);
            diagonal.push(own);
        }
        (b, diagonal)
    }
}

pub(super) fn dot<V: Unknown>(a: &[V], b: &[V]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x.inner(*y)).sum()
}

/// Fair one selection into `out` as moved `(vertex, target)` pairs in mm in graph row order;
/// zero weights hold, non-finite or unchanged targets are omitted, invalid input clears `out`.
pub fn fair_selection<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    feature_size_mm: f64,
    scratch: &mut FairingScratch,
    out: &mut Vec<(u32, DVec3)>,
) {
    out.clear();
    let Some(mut job) = FairingJob::<DVec3>::new(surface, selection, feature_size_mm, scratch)
    else {
        return;
    };
    job.advance(MAX_SOLVE_STEPS);
    job.targets(out);
    job.recycle(scratch);
}

/// True when `selection` is non-empty, weights are finite in `0..=1`, ids are
/// unique, and ids and neighbors are below `vertex_count`.
pub(super) fn selection_is_valid<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
) -> bool {
    let mut seen = FxHashSet::default();
    !selection.is_empty()
        && selection.iter().all(|&(vertex, weight)| {
            (vertex as usize) < surface.vertex_count()
                && weight.is_finite()
                && (0.0..=1.0).contains(&weight)
                && seen.insert(vertex)
                && surface
                    .neighbors(vertex)
                    .iter()
                    .all(|&neighbor| (neighbor as usize) < surface.vertex_count())
        })
}

fn map_selection_slots<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    scratch: &mut FairingScratch,
) {
    for &vertex in &scratch.touched {
        if let Some(slot) = scratch.slot_of.get_mut(vertex as usize) {
            *slot = u32::MAX;
        }
    }
    scratch.slot_of.resize(surface.vertex_count(), u32::MAX);
    scratch.touched.clear();
    for (row, &(vertex, _)) in selection.iter().enumerate() {
        scratch.slot_of[vertex as usize] = row as u32;
        scratch.touched.push(vertex);
    }
}

/// Reverse breadth-first order per movable component, neighbors by (degree, id); zero weights last.
pub(super) fn graph_order_rows<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    scratch: &mut FairingScratch,
) -> Vec<(u32, f64)> {
    map_selection_slots(surface, selection, scratch);

    let mut degree = vec![0usize; selection.len()];
    for (row, &(vertex, weight)) in selection.iter().enumerate() {
        if weight <= 0.0 {
            continue;
        }
        degree[row] = surface
            .neighbors(vertex)
            .iter()
            .filter(|&&neighbor| {
                let slot = scratch.slot_of[neighbor as usize];
                slot != u32::MAX && selection[slot as usize].1 > 0.0
            })
            .count();
    }

    let mut visited = vec![false; selection.len()];
    let mut queue = Vec::with_capacity(selection.len());
    let mut adjacent = Vec::with_capacity(8);
    let mut rows = Vec::with_capacity(selection.len());
    loop {
        let start = (0..selection.len())
            .filter(|&row| selection[row].1 > 0.0 && !visited[row])
            .min_by_key(|&row| (degree[row], selection[row].0));
        let Some(start) = start else {
            break;
        };
        let component_start = rows.len();
        visited[start] = true;
        queue.push(start);
        let mut cursor = 0;
        while cursor < queue.len() {
            let row = queue[cursor];
            cursor += 1;
            rows.push(row);
            adjacent.clear();
            for &neighbor in surface.neighbors(selection[row].0) {
                let slot = scratch.slot_of[neighbor as usize];
                if slot != u32::MAX {
                    let neighbor_row = slot as usize;
                    if selection[neighbor_row].1 > 0.0 && !visited[neighbor_row] {
                        adjacent.push(neighbor_row);
                    }
                }
            }
            adjacent.sort_unstable_by_key(|&row| (degree[row], selection[row].0));
            for &neighbor_row in &adjacent {
                if !visited[neighbor_row] {
                    visited[neighbor_row] = true;
                    queue.push(neighbor_row);
                }
            }
        }
        rows[component_start..].reverse();
        queue.clear();
    }

    let mut ordered = Vec::with_capacity(selection.len());
    ordered.extend(rows.into_iter().map(|row| selection[row]));
    ordered.extend(
        selection
            .iter()
            .copied()
            .filter(|&(_, weight)| weight <= 0.0),
    );
    ordered
}

pub(super) fn build_system<S: FairingSurface + ?Sized>(
    surface: &S,
    selection: &[(u32, f64)],
    scratch: &mut FairingScratch,
) -> Option<FairingSystem> {
    let count = selection.len();
    map_selection_slots(surface, selection, scratch);
    let FairingSystem {
        mut row_start,
        mut column,
        mut weight,
        mut position,
        mut mass,
        mut free_row,
        mut free,
    } = scratch.recycled.take().unwrap_or_default();
    free_row.clear();
    free_row.resize(count, u32::MAX);
    free.clear();
    let mut free_count = 0u32;
    for &(_, weight) in selection {
        let movable = weight > 0.0;
        free.push(movable);
        free_count += u32::from(movable);
    }
    if free_count == 0 {
        return None;
    }
    let mut next_free = 0u32;
    for (row, movable) in free.iter().enumerate() {
        if *movable {
            free_row[row] = next_free;
            next_free += 1;
        }
    }

    row_start.clear();
    column.clear();
    weight.clear();
    position.clear();
    mass.clear();
    row_start.push(0u32);
    for &(vertex, _) in selection {
        let here = surface.position(vertex);
        position.push(here);
        mass.push(surface.vertex_area(vertex).max(MIN_VERTEX_AREA_MM2));
        for (neighbor_slot, &neighbor) in surface.neighbors(vertex).iter().enumerate() {
            let slot = scratch.slot_of[neighbor as usize];
            if slot == u32::MAX {
                continue;
            }
            column.push(slot);
            weight.push(surface.neighbor_weight(vertex, neighbor_slot));
        }
        row_start.push(column.len() as u32);
    }
    Some(FairingSystem {
        row_start,
        column,
        weight,
        position,
        free,
        mass,
        free_row,
    })
}

#[cfg(test)]
mod tests;
