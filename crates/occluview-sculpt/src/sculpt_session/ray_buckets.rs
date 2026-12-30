//! Spatial triangle bucket index for sculpt ray traversal with overflow spill.

use super::DVec3;

type GridCell = (i32, i32, i32);

pub(super) type CellSpan = (GridCell, GridCell);

/// Triangle-to-cell references any ray index may hold, and the most one triangle may take.
const MIN_BUCKET_REFERENCES: usize = 1 << 20;

/// References budgeted per triangle of a large mesh. Every ray tests the whole spill list, so a
/// budget that does not grow with the mesh makes each cast linear in the file size.
const BUCKET_REFERENCES_PER_TRIANGLE: usize = 4;

fn bucket_reference_budget(triangles: usize) -> usize {
    MIN_BUCKET_REFERENCES.max(triangles.saturating_mul(BUCKET_REFERENCES_PER_TRIANGLE))
}

fn cells_in_span(span: CellSpan) -> impl Iterator<Item = GridCell> {
    let (first, last) = span;
    (first.0..=last.0).flat_map(move |x| {
        (first.1..=last.1).flat_map(move |y| (first.2..=last.2).map(move |z| (x, y, z)))
    })
}

fn span_cell_count(span: CellSpan) -> Option<usize> {
    let extent = |low: i32, high: i32| {
        u64::try_from(
            i64::from(high)
                .checked_sub(i64::from(low))?
                .checked_add(1)?,
        )
        .ok()
    };
    let (low, high) = span;
    let cells = extent(low.0, high.0)?
        .checked_mul(extent(low.1, high.1)?)?
        .checked_mul(extent(low.2, high.2)?)?;
    usize::try_from(cells).ok()
}

fn cell_coordinate(value: f64, origin: f64, cell: f64) -> Option<i32> {
    let coordinate = ((value - origin) / cell).floor();
    if !coordinate.is_finite()
        || coordinate < f64::from(i32::MIN)
        || coordinate > f64::from(i32::MAX)
    {
        return None;
    }
    Some(coordinate as i32)
}

#[derive(Default)]
pub(super) struct TriBuckets {
    /// Cell edge length in millimeters; must be positive, else every span spills.
    pub(super) cell_size_mm: f64,
    pub(super) origin_mm: DVec3,
    pub(super) min_cell: GridCell,
    pub(super) max_cell: GridCell,
    /// Per-axis count of occupied cells.
    pub(super) occupied_axes: [std::collections::BTreeMap<i32, usize>; 3],
    pub(super) cell_triangles: crate::hash::FxHashMap<GridCell, Vec<u32>>,
    /// Per triangle, its regular cell span; `None` means it is scanned from `spilled_triangles`.
    pub(super) triangle_cells: Vec<Option<CellSpan>>,
    /// Ascending live triangle ids not represented in `cell_triangles`.
    pub(super) spilled_triangles: Vec<u32>,
    bucket_references: usize,
    /// Set from the largest triangle count indexed so far; see [`bucket_reference_budget`].
    reference_budget: usize,
}

impl TriBuckets {
    pub(super) fn build(verts: &[f32], tris: &[u32], cell: f64) -> TriBuckets {
        let mut lo = DVec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let v = |i: u32| {
            let k = i as usize * 3;
            DVec3::new(verts[k] as f64, verts[k + 1] as f64, verts[k + 2] as f64)
        };
        for i in 0..verts.len() / 3 {
            let p = v(i as u32);
            lo = lo.min(p);
        }
        let mut grid = TriBuckets {
            cell_size_mm: cell,
            origin_mm: lo,
            min_cell: (0, 0, 0),
            max_cell: (0, 0, 0),
            occupied_axes: Default::default(),
            cell_triangles: crate::hash::FxHashMap::default(),
            triangle_cells: Vec::with_capacity(tris.len() / 3),
            spilled_triangles: Vec::new(),
            bucket_references: 0,
            reference_budget: bucket_reference_budget(tris.len() / 3),
        };
        let mut spilled = Vec::new();
        for (ti, _) in tris.as_chunks::<3>().0.iter().enumerate() {
            let triangle = ti as u32;
            let span = grid.span_of_triangle(verts, tris, triangle);
            let indexed = grid.try_index_triangle(triangle, span, &mut spilled);
            grid.triangle_cells.push(indexed);
        }
        grid.spilled_triangles = spilled;
        grid.refresh_occupied_bounds();
        grid
    }

    fn budget(&self) -> usize {
        self.reference_budget.max(MIN_BUCKET_REFERENCES)
    }

    pub(super) fn reserve_growth(&mut self, triangles: usize) {
        self.triangle_cells.reserve(triangles);
        self.spilled_triangles.reserve(triangles);
    }

    pub(super) fn refresh_occupied_bounds(&mut self) {
        let low = std::array::from_fn::<_, 3, _>(|axis| {
            self.occupied_axes[axis]
                .first_key_value()
                .map_or(0, |(&key, _)| key)
        });
        let high = std::array::from_fn::<_, 3, _>(|axis| {
            self.occupied_axes[axis]
                .last_key_value()
                .map_or(0, |(&key, _)| key)
        });
        self.min_cell = (low[0], low[1], low[2]);
        self.max_cell = (high[0], high[1], high[2]);
    }

    pub(super) fn span_for_points(&self, a: DVec3, b: DVec3, c: DVec3) -> Option<CellSpan> {
        let low = a.min(b).min(c);
        let high = a.max(b).max(c);
        Some((
            (
                cell_coordinate(low.x, self.origin_mm.x, self.cell_size_mm)?,
                cell_coordinate(low.y, self.origin_mm.y, self.cell_size_mm)?,
                cell_coordinate(low.z, self.origin_mm.z, self.cell_size_mm)?,
            ),
            (
                cell_coordinate(high.x, self.origin_mm.x, self.cell_size_mm)?,
                cell_coordinate(high.y, self.origin_mm.y, self.cell_size_mm)?,
                cell_coordinate(high.z, self.origin_mm.z, self.cell_size_mm)?,
            ),
        ))
    }

    fn span_of_triangle(&self, verts: &[f32], tris: &[u32], triangle: u32) -> Option<CellSpan> {
        let offset = triangle as usize * 3;
        let vertex = |index: u32| {
            let k = index as usize * 3;
            DVec3::new(verts[k] as f64, verts[k + 1] as f64, verts[k + 2] as f64)
        };
        self.span_for_points(
            vertex(tris[offset]),
            vertex(tris[offset + 1]),
            vertex(tris[offset + 2]),
        )
    }

    fn note_occupancy(&mut self, cell: GridCell, occupied: bool) {
        for (axis, coordinate) in [cell.0, cell.1, cell.2].into_iter().enumerate() {
            if occupied {
                *self.occupied_axes[axis].entry(coordinate).or_default() += 1;
            } else if let std::collections::btree_map::Entry::Occupied(mut entry) =
                self.occupied_axes[axis].entry(coordinate)
            {
                *entry.get_mut() -= 1;
                if *entry.get() == 0 {
                    entry.remove();
                }
            }
        }
    }

    fn add_triangle_to_buckets(&mut self, triangle: u32, span: CellSpan, references: usize) {
        for cell in cells_in_span(span) {
            let became_occupied = {
                let entries = self.cell_triangles.entry(cell).or_default();
                let was_empty = entries.is_empty();
                // Ids are unique per cell but not sorted; ray hits break distance ties by id.
                entries.push(triangle);
                was_empty
            };
            if became_occupied {
                self.note_occupancy(cell, true);
            }
        }
        self.bucket_references += references;
        debug_assert!(self.bucket_references <= self.budget());
    }

    fn remove_triangles_from_cells(
        &mut self,
        cells: &[GridCell],
        mut should_remove: impl FnMut(u32) -> bool,
    ) -> usize {
        let mut removed_references = 0;
        #[cfg(test)]
        let mut cell_passes = 0;
        for &cell in cells {
            let became_empty = if let Some(entries) = self.cell_triangles.get_mut(&cell) {
                #[cfg(test)]
                {
                    cell_passes += 1;
                }
                let old_len = entries.len();
                entries.retain(|&candidate| !should_remove(candidate));
                removed_references += old_len - entries.len();
                entries.is_empty()
            } else {
                false
            };
            if became_empty {
                self.cell_triangles.remove(&cell);
                self.note_occupancy(cell, false);
            }
        }
        #[cfg(test)]
        {
            test_support::record_batch_cell_passes(cell_passes);
        }
        removed_references
    }

    /// Merge ascending spill ids into the ascending list in place.
    fn merge_spilled_triangles(&mut self, additions: &[u32]) {
        if additions.is_empty() {
            return;
        }
        let mut old = self.spilled_triangles.len();
        let mut added = additions.len();
        self.spilled_triangles.reserve(added);
        self.spilled_triangles.extend_from_slice(additions);
        let mut write = old + added;
        while old > 0 && added > 0 {
            write -= 1;
            if self.spilled_triangles[old - 1] > additions[added - 1] {
                self.spilled_triangles[write] = self.spilled_triangles[old - 1];
                old -= 1;
            } else {
                self.spilled_triangles[write] = additions[added - 1];
                added -= 1;
            }
        }
        while added > 0 {
            write -= 1;
            self.spilled_triangles[write] = additions[added - 1];
            added -= 1;
        }
    }

    fn try_index_triangle(
        &mut self,
        triangle: u32,
        candidate: Option<CellSpan>,
        spilled: &mut Vec<u32>,
    ) -> Option<CellSpan> {
        let Some((span, references)) =
            candidate.and_then(|span| span_cell_count(span).map(|references| (span, references)))
        else {
            spilled.push(triangle);
            return None;
        };
        if references > MIN_BUCKET_REFERENCES
            || references > self.budget().saturating_sub(self.bucket_references)
        {
            spilled.push(triangle);
            return None;
        }
        self.add_triangle_to_buckets(triangle, span, references);
        Some(span)
    }

    pub(super) fn update_triangles(&mut self, verts: &[f32], tris: &[u32], triangles: &[u32]) {
        let mut touched = triangles.to_vec();
        touched.sort_unstable();
        touched.dedup();
        if touched.is_empty() {
            return;
        }
        #[cfg(test)]
        {
            test_support::reset_batch_cell_passes();
        }
        let updates: Vec<_> = touched
            .iter()
            .map(|&triangle| (triangle, self.span_of_triangle(verts, tris, triangle)))
            .collect();

        let mut affected_cells = Vec::new();
        let mut references = 0;
        for &(triangle, _) in &updates {
            if let Some(span) = self.triangle_cells[triangle as usize].take() {
                references += span_cell_count(span).unwrap_or(0);
                affected_cells.extend(cells_in_span(span));
            }
        }
        affected_cells.sort_unstable();
        affected_cells.dedup();

        let removed_references = self.remove_triangles_from_cells(&affected_cells, |triangle| {
            touched.binary_search(&triangle).is_ok()
        });
        debug_assert_eq!(removed_references, references);
        debug_assert!(self.bucket_references >= references);
        self.bucket_references -= references;
        let mut touched_index = 0;
        self.spilled_triangles.retain(|&triangle| {
            while touched_index < touched.len() && touched[touched_index] < triangle {
                touched_index += 1;
            }
            let remove = touched.get(touched_index) == Some(&triangle);
            if remove {
                touched_index += 1;
            }
            !remove
        });
        let mut spilled = Vec::new();
        for (triangle, next) in updates {
            let indexed = self.try_index_triangle(triangle, next, &mut spilled);
            self.triangle_cells[triangle as usize] = indexed;
        }
        self.merge_spilled_triangles(&spilled);
        self.refresh_occupied_bounds();
    }

    pub(super) fn insert_triangles(
        &mut self,
        verts: &[f32],
        tris: &[u32],
        first_new: u32,
        live_tris: u32,
    ) {
        let count = (tris.len() / 3).min(live_tris as usize);
        self.reference_budget = self.reference_budget.max(bucket_reference_budget(count));
        let mut spilled = Vec::new();
        for index in first_new as usize..count {
            let triangle = index as u32;
            let span = self.span_of_triangle(verts, tris, triangle);
            let indexed = self.try_index_triangle(triangle, span, &mut spilled);
            self.triangle_cells.push(indexed);
        }
        self.merge_spilled_triangles(&spilled);
        self.refresh_occupied_bounds();
    }

    pub(super) fn drop_triangles(&mut self, from_id: u32) {
        let from = (from_id as usize).min(self.triangle_cells.len());
        #[cfg(test)]
        {
            test_support::reset_batch_cell_passes();
        }
        let mut affected_cells = Vec::new();
        let mut references = 0;
        for index in from..self.triangle_cells.len() {
            if let Some(span) = self.triangle_cells[index].take() {
                references += span_cell_count(span).unwrap_or(0);
                affected_cells.extend(cells_in_span(span));
            }
        }
        affected_cells.sort_unstable();
        affected_cells.dedup();
        let removed_references =
            self.remove_triangles_from_cells(&affected_cells, |triangle| triangle >= from_id);
        debug_assert_eq!(removed_references, references);
        debug_assert!(self.bucket_references >= references);
        self.bucket_references -= references;
        self.spilled_triangles
            .retain(|&triangle| triangle < from_id);
        self.triangle_cells.truncate(from);
        self.refresh_occupied_bounds();
    }

    pub(super) fn reconcile_history(
        &mut self,
        verts: &[f32],
        tris: &[u32],
        live_tris: u32,
        changed: &[u32],
    ) {
        let indexed = self.triangle_cells.len() as u32;
        if indexed > live_tris {
            self.drop_triangles(live_tris);
        }
        let common = indexed.min(live_tris);
        let mut existing: Vec<u32> = changed
            .iter()
            .copied()
            .filter(|&triangle| triangle < common)
            .collect();
        existing.sort_unstable();
        existing.dedup();
        if !existing.is_empty() {
            self.update_triangles(verts, tris, &existing);
        }
        if indexed < live_tris {
            self.insert_triangles(verts, tris, indexed, live_tris);
        }
    }
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
