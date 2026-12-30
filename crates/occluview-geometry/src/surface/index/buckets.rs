//! Triangle buckets of the uniform grid and the empty-space gaps between them.

use std::sync::atomic::Ordering;

use glam::DVec3;
use rayon::prelude::*;

use super::SurfaceIndex;
use crate::surface::control::{GeometryControl, GeometryStop, allocated_vec};
use crate::surface::grid::{COARSE_BLOCK, block_count, cell_count, sweep};
use crate::surface::key_groups::running_total;
use crate::surface::parallel::{atomics, plain};

/// Triangles, or cells, one task handles.
const TASK: usize = 1 << 13;

/// Cell visits a task holds back before it charges them.
const CHARGE: u64 = 1 << 12;

impl SurfaceIndex {
    /// File every triangle under each cell its box touches, ascending within a cell.
    pub(super) fn with_buckets(mut self, control: &GeometryControl) -> Result<Self, GeometryStop> {
        let refused = |stop| control.stop(stop);
        let cells = cell_count(self.dims);
        let bytes = cells
            .checked_add(1)
            .and_then(|n| n.checked_mul(12))
            .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?;
        let temporary = control.reserve(bytes)?;
        control.charge_operations(cells as u64 * 3)?;
        let counts = atomics(cells, 0).map_err(refused)?;
        self.for_each_filing(control, |cell, _| {
            counts[cell].fetch_add(1, Ordering::Relaxed);
        })?;
        let starts = running_total(&counts).map_err(refused)?;
        let total = starts.last().copied().unwrap_or(0) as usize;
        let resident = control.reserve(
            total
                .checked_add(cells + 1)
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?,
        )?;
        control.charge_operations(total as u64)?;
        let items = atomics(total, 0).map_err(refused)?;
        // Tasks race for the places inside a cell; sorting each cell settles them.
        self.for_each_filing(control, |cell, triangle| {
            let left = counts[cell].fetch_sub(1, Ordering::Relaxed);
            items[(starts[cell] + left - 1) as usize].store(triangle, Ordering::Relaxed);
        })?;
        let mut items = plain(items);
        let mut stretches = Vec::with_capacity(cells.div_ceil(TASK));
        let mut rest = items.as_mut_slice();
        for first in (0..cells).step_by(TASK) {
            let bounds = &starts[first..=(first + TASK).min(cells)];
            let length = bounds[bounds.len() - 1] - bounds[0];
            let (stretch, after) = rest.split_at_mut(length as usize);
            stretches.push((bounds, stretch));
            rest = after;
        }
        stretches.into_par_iter().for_each(|(bounds, stretch)| {
            for pair in bounds.windows(2) {
                let cell = (pair[0] - bounds[0]) as usize..(pair[1] - bounds[0]) as usize;
                stretch[cell].sort_unstable();
            }
        });
        self.starts = starts;
        self.items = items;
        self.memory.push(resident);
        drop(temporary);
        Ok(self)
    }

    /// Visit every `(cell, triangle)` pair on every core, in no set order.
    fn for_each_filing(
        &self,
        control: &GeometryControl,
        file: impl Fn(usize, u32) + Sync,
    ) -> Result<(), GeometryStop> {
        self.facet_bounds
            .par_chunks(TASK)
            .enumerate()
            .try_for_each(|(task, bounds)| {
                let mut visits = 0;
                for (slot, &bounds) in (task * TASK..).zip(bounds) {
                    let triangle = u32::try_from(slot)
                        .map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
                    self.for_each_cell(bounds, |cell| {
                        file(cell, triangle);
                        visits += 1;
                        if visits == CHARGE {
                            visits = 0;
                            return control.charge_operations(CHARGE);
                        }
                        Ok(())
                    })?;
                }
                control.charge_operations(visits)
            })
    }

    fn for_each_cell(
        &self,
        bounds: (DVec3, DVec3),
        mut visit: impl FnMut(usize) -> Result<(), GeometryStop>,
    ) -> Result<(), GeometryStop> {
        let low = self.cell_of(bounds.0);
        let high = self.cell_of(bounds.1);
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    if let Some(cell) = self.cell_index([x, y, z]) {
                        visit(cell)?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn with_gaps(mut self, control: &GeometryControl) -> Result<Self, GeometryStop> {
        let blocks = [
            block_count(self.dims[0]),
            block_count(self.dims[1]),
            block_count(self.dims[2]),
        ];
        let count = cell_count(blocks);
        let memory = control.reserve(count)?;
        let mut gaps = allocated_vec(count, control)?;
        for _ in 0..count {
            control.charge_operations(1)?;
            gaps.push(u8::MAX);
        }
        control.charge_operations(self.starts.len() as u64)?;
        let layer = cell_count([blocks[0], blocks[1], 1]);
        let depths: Vec<i64> = (0..blocks[2]).collect();
        gaps.par_chunks_mut(layer)
            .zip(depths)
            .for_each(|(layer, z)| {
                let rows = (0..blocks[1]).flat_map(|y| (0..blocks[0]).map(move |x| [x, y, z]));
                for (gap, block) in layer.iter_mut().zip(rows) {
                    if self.block_occupied(block) {
                        *gap = 0;
                    }
                }
            });
        sweep(blocks, &mut gaps, true, control)?;
        sweep(blocks, &mut gaps, false, control)?;
        self.blocks = blocks;
        self.gaps = gaps;
        self.memory.push(memory);
        Ok(self)
    }

    /// Whether any cell of a coarse block holds a triangle.
    fn block_occupied(&self, block: [i64; 3]) -> bool {
        let low = block.map(|at| at * COARSE_BLOCK);
        let high: [i64; 3] =
            std::array::from_fn(|axis| (low[axis] + COARSE_BLOCK).min(self.dims[axis]));
        (low[2]..high[2]).any(|z| {
            (low[1]..high[1]).any(|y| {
                let run = [low[0], high[0] - 1].map(|x| self.cell_index([x, y, z]));
                let [Some(first), Some(last)] = run else {
                    return false;
                };
                self.starts.get(first) != self.starts.get(last + 1)
            })
        })
    }
}
