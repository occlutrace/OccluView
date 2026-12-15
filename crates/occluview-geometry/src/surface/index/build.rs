//! Construction entry point for `SurfaceIndex`: frame mapping, welding, facet
//! filtering, component grouping and the initial allocation. Bucket and gap-map
//! storage are filled by `with_buckets` and `with_gaps` below.

use std::collections::HashMap;

use glam::{DAffine3, DVec3};

use super::{mapped_normal, SurfaceIndex, CELL_EDGE_FACTOR, MAX_CELLS, MIN_DOUBLE_AREA};
use crate::surface::control::{allocated_vec, GeometryControl, GeometryStop};
use crate::surface::grid::{block_count, cell_count, flat_index, grid_dims, sweep, COARSE_BLOCK};
use crate::surface::soup::Soup;
use crate::surface::topology::TopologyBuilder;
use crate::surface::triangle::{canonical_bits, longest_edge, read_triangle};
use crate::surface::union_find::{join_components, root_of};

fn bounded_grid(extent: DVec3, mean_edge: f64) -> (f64, [i64; 3]) {
    let diagonal = extent.length().max(1e-3);
    let mut cell = (mean_edge * CELL_EDGE_FACTOR).clamp(1e-3, diagonal);
    let mut dims = grid_dims(extent, cell);
    while cell_count(dims) > MAX_CELLS {
        cell *= 2.0;
        dims = grid_dims(extent, cell);
    }
    (cell, dims)
}

impl SurfaceIndex {
    /// Weld triangle corners by exact position bits with signed zero canonicalized, keep
    /// facets whose double area exceeds `MIN_DOUBLE_AREA` (at or below become edge connectors),
    /// group connected kept facets into components, then fill buckets and the coarse gap map.
    /// `None` if no kept facet remains.
    #[allow(clippy::cast_precision_loss)]
    #[expect(
        clippy::too_many_lines,
        reason = "one ordered topology and allocation transaction"
    )]
    pub(super) fn try_build(
        soup: Soup<'_>,
        affine: DAffine3,
        control: &GeometryControl,
    ) -> Result<Option<Self>, GeometryStop> {
        control.charge_operations(1)?;
        if !affine.is_finite() {
            return Err(GeometryStop::Numerical);
        }
        let determinant = affine.matrix3.determinant();
        let normal_matrix = if determinant.is_finite() && determinant != 0. {
            let inverse = affine.matrix3.inverse().transpose();
            inverse.is_finite().then_some(inverse)
        } else {
            None
        };
        let mut normal_frame_valid = normal_matrix.is_some();
        let vertices = soup.vertex_count();
        let triangles = soup.triangle_count();
        let limits = control.limits();
        if vertices > limits.input_vertices
            || triangles > limits.input_triangles
            || triangles > u32::MAX as usize
        {
            return Err(control.stop(GeometryStop::ResourceLimit));
        }
        // Conservative estimate for hash tables, topology and builder storage at peak.
        let bytes = triangles
            .checked_mul(1024)
            .and_then(|n| vertices.checked_mul(256).and_then(|v| n.checked_add(v)))
            .and_then(|n| n.checked_add(4096))
            .ok_or(GeometryStop::ResourceLimit)?;
        let mut allocation = control.reserve(bytes)?;
        let mut corners = allocated_vec(triangles, control)?;
        let mut facet_bounds = allocated_vec(triangles, control)?;
        let mut normals = allocated_vec(triangles, control)?;
        let mut sources = allocated_vec(triangles, control)?;
        let mut parent: Vec<usize> = allocated_vec(vertices, control)?;
        let mut sizes = allocated_vec(vertices, control)?;
        let mut bounds = allocated_vec(vertices, control)?;
        let mut roots = allocated_vec(vertices, control)?;
        for vertex in 0..vertices {
            control.charge_operations(1)?;
            parent.push(vertex);
            sizes.push(1usize);
            bounds.push(None::<(DVec3, DVec3)>);
            roots.push(usize::MAX);
        }
        let mut positions = HashMap::<[u64; 3], usize>::new();
        positions
            .try_reserve(vertices.min(triangles.saturating_mul(3)))
            .map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
        let mut anchors = allocated_vec(triangles, control)?;
        let mut topology = TopologyBuilder::with_capacity(
            vertices.min(triangles.saturating_mul(3)),
            triangles,
            control,
        )?;
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        let mut edge_total = 0.;
        let mut area = 0.;
        for (source, ids) in soup.indices.as_chunks::<3>().0.iter().enumerate() {
            control.charge_operations(1)?;
            if ids.iter().any(|&id| soup.is_excluded(id as usize)) {
                continue;
            }
            let Some(local) = read_triangle(soup.positions, vertices, ids) else {
                continue;
            };
            let points = local.map(|p| affine.transform_point3(p));
            if points.iter().any(|p| !p.is_finite()) {
                return Err(GeometryStop::Numerical);
            }
            let mut welded = [0; 3];
            for corner in 0..3 {
                control.charge_operations(1)?;
                let vertex = ids[corner] as usize;
                let key = local[corner].to_array().map(canonical_bits);
                let first = *positions.entry(key).or_insert(vertex);
                join_components(&mut parent, &mut sizes, first, vertex);
                welded[corner] = first;
            }
            let cross = (points[1] - points[0]).cross(points[2] - points[0]);
            let length = cross.length();
            if !length.is_finite() {
                return Err(GeometryStop::Numerical);
            }
            if length <= MIN_DOUBLE_AREA {
                topology.add_connector(welded, control)?;
                continue;
            }
            let edge = longest_edge(&points);
            if !(edge_total + edge).is_finite() || !(area + length * 0.5).is_finite() {
                return Err(GeometryStop::Numerical);
            }
            for point in points {
                min = min.min(point);
                max = max.max(point);
            }
            join_components(&mut parent, &mut sizes, ids[0] as usize, ids[1] as usize);
            join_components(&mut parent, &mut sizes, ids[1] as usize, ids[2] as usize);
            anchors.push(ids[0] as usize);
            let local_cross = (local[1] - local[0]).cross(local[2] - local[0]);
            let mapped = normal_matrix.and_then(|matrix| mapped_normal(matrix, local_cross));
            normal_frame_valid &= mapped.is_some();
            let normal = mapped.unwrap_or(cross / length);
            topology.add_kept(welded, &points, normal, control)?;
            corners.push(points);
            facet_bounds.push((
                points[0].min(points[1]).min(points[2]),
                points[0].max(points[1]).max(points[2]),
            ));
            normals.push(normal);
            sources.push(u32::try_from(source).map_err(|_| GeometryStop::ResourceLimit)?);
            edge_total += edge;
            area += length * 0.5;
        }
        if corners.is_empty() {
            return Ok(None);
        }
        for (&(low, high), &anchor) in facet_bounds.iter().zip(&anchors) {
            control.charge_operations(1)?;
            let root = root_of(&mut parent, anchor);
            let entry = &mut bounds[root];
            *entry = Some(entry.map_or((low, high), |(a, b)| (a.min(low), b.max(high))));
        }
        let mut components = allocated_vec(corners.len().min(vertices), control)?;
        for (root, bound) in bounds.into_iter().enumerate() {
            control.charge_operations(1)?;
            if let Some(bound) = bound {
                roots[root] = components.len();
                components.push(bound);
            }
        }
        let mut triangle_components = allocated_vec(corners.len(), control)?;
        for anchor in anchors {
            control.charge_operations(1)?;
            triangle_components.push(roots[root_of(&mut parent, anchor)]);
        }
        let extent = max - min;
        if !extent.is_finite() || !extent.length().is_finite() {
            return Err(GeometryStop::Numerical);
        }
        let (cell, dims) = bounded_grid(extent, edge_total / corners.len() as f64);
        let topology = topology.finish(control)?;
        drop(parent);
        drop(sizes);
        drop(positions);
        drop(roots);
        // Scratch is dropped; charge resident arrays: 256 bytes per allocated triangle slot for
        // facet, topology and component arrays, 16 per dense vertex normal, 4096 fixed overhead.
        let resident = corners
            .capacity()
            .saturating_mul(256)
            .saturating_add(topology.vertex_normals.capacity().saturating_mul(16))
            .saturating_add(4096);
        allocation.shrink_to(resident);
        let mut memory = allocated_vec(4, control)?;
        memory.push(allocation);
        let index = Self {
            corners,
            facet_bounds,
            normals,
            sources,
            min,
            max,
            cell,
            dims,
            starts: Vec::new(),
            items: Vec::new(),
            blocks: [1; 3],
            gaps: Vec::new(),
            components,
            triangle_components,
            topology,
            surface_area_mm2: area,
            memory,
            query_control: None,
            default_control: GeometryControl::unlimited(),
            normal_frame_valid,
        };
        Ok(Some(index.with_buckets(control)?.with_gaps(control)?))
    }

    fn with_buckets(mut self, control: &GeometryControl) -> Result<Self, GeometryStop> {
        let cells = cell_count(self.dims);
        let bytes = cells
            .checked_add(1)
            .and_then(|n| n.checked_mul(12))
            .ok_or(GeometryStop::ResourceLimit)?;
        let temporary = control.reserve(bytes)?;
        let mut counts = allocated_vec(cells + 1, control)?;
        for _ in 0..=cells {
            control.charge_operations(1)?;
            counts.push(0u32);
        }
        for &bounds in &self.facet_bounds {
            self.for_each_cell(bounds, control, |cell| {
                counts[cell + 1] = counts[cell + 1]
                    .checked_add(1)
                    .ok_or(GeometryStop::ResourceLimit)?;
                Ok(())
            })?;
        }
        for slot in 1..counts.len() {
            control.charge_operations(1)?;
            counts[slot] = counts[slot]
                .checked_add(counts[slot - 1])
                .ok_or(GeometryStop::ResourceLimit)?;
        }
        let total = counts.last().copied().unwrap_or(0) as usize;
        let resident = control.reserve(
            total
                .checked_add(cells + 1)
                .and_then(|n| n.checked_mul(4))
                .ok_or(GeometryStop::ResourceLimit)?,
        )?;
        let mut items = allocated_vec(total, control)?;
        for _ in 0..total {
            control.charge_operations(1)?;
            items.push(0u32);
        }
        let mut cursor = allocated_vec(counts.len(), control)?;
        for &count in &counts {
            control.charge_operations(1)?;
            cursor.push(count);
        }
        for (triangle, &bounds) in self.facet_bounds.iter().enumerate() {
            let triangle = u32::try_from(triangle).map_err(|_| GeometryStop::ResourceLimit)?;
            self.for_each_cell(bounds, control, |cell| {
                let slot = cursor[cell] as usize;
                if let Some(item) = items.get_mut(slot) {
                    *item = triangle;
                }
                cursor[cell] = cursor[cell]
                    .checked_add(1)
                    .ok_or(GeometryStop::ResourceLimit)?;
                Ok(())
            })?;
        }
        self.starts = counts;
        self.items = items;
        self.memory.push(resident);
        drop(cursor);
        drop(temporary);
        Ok(self)
    }

    fn for_each_cell(
        &self,
        bounds: (DVec3, DVec3),
        control: &GeometryControl,
        mut visit: impl FnMut(usize) -> Result<(), GeometryStop>,
    ) -> Result<(), GeometryStop> {
        let low = self.cell_of(bounds.0);
        let high = self.cell_of(bounds.1);
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    control.charge_operations(1)?;
                    if let Some(cell) = self.cell_index([x, y, z]) {
                        visit(cell)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn with_gaps(mut self, control: &GeometryControl) -> Result<Self, GeometryStop> {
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
        let mut cell = 0usize;
        for z in 0..self.dims[2] {
            for y in 0..self.dims[1] {
                for x in 0..self.dims[0] {
                    control.charge_operations(1)?;
                    let occupied = self.starts.get(cell) != self.starts.get(cell + 1);
                    cell += 1;
                    if occupied {
                        if let Some(entry) = flat_index(
                            blocks,
                            [x / COARSE_BLOCK, y / COARSE_BLOCK, z / COARSE_BLOCK]
                        )
                        .and_then(|flat| gaps.get_mut(flat))
                        {
                            *entry = 0;
                        }
                    }
                }
            }
        }
        sweep(blocks, &mut gaps, true, control)?;
        sweep(blocks, &mut gaps, false, control)?;
        self.blocks = blocks;
        self.gaps = gaps;
        self.memory.push(memory);
        Ok(self)
    }
}
