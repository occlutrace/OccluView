//! Builds `SurfaceIndex`: frame mapping, welding, facet filtering, component grouping
//! and allocation.


use glam::{DAffine3, DMat3, DVec3};
use rayon::prelude::*;

use super::{CELL_EDGE_FACTOR, MAX_CELLS, MIN_DOUBLE_AREA, SurfaceIndex, mapped_normal};
use crate::surface::control::{GeometryControl, GeometryStop, allocated_vec};
use crate::surface::grid::{COARSE_BLOCK, block_count, cell_count, flat_index, grid_dims, sweep};
use crate::surface::soup::Soup;
use crate::surface::topology::TopologyBuilder;
use crate::surface::triangle::{longest_edge, read_triangle};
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

struct IndexBuildState {
    corners: Vec<[DVec3; 3]>,
    facet_bounds: Vec<(DVec3, DVec3)>,
    normals: Vec<DVec3>,
    sources: Vec<u32>,
    parent: Vec<usize>,
    sizes: Vec<usize>,
    anchors: Vec<usize>,
    topology: TopologyBuilder,
    min: DVec3,
    max: DVec3,
    edge_total: f64,
    area: f64,
    normal_frame_valid: bool,
    vertices: usize,
}

impl IndexBuildState {
    fn new(
        vertices: usize,
        triangles: usize,
        control: &GeometryControl,
    ) -> Result<Self, GeometryStop> {
        let corners = allocated_vec(triangles, control)?;
        let facet_bounds = allocated_vec(triangles, control)?;
        let normals = allocated_vec(triangles, control)?;
        let sources = allocated_vec(triangles, control)?;
        let mut parent: Vec<usize> = allocated_vec(vertices, control)?;
        let mut sizes = allocated_vec(vertices, control)?;
        for vertex in 0..vertices {
            control.charge_operations(1)?;
            parent.push(vertex);
            sizes.push(1usize);
        }
        let anchors = allocated_vec(triangles, control)?;
        let topology = TopologyBuilder::with_capacity(
            vertices.min(triangles.saturating_mul(3)),
            triangles,
            control,
        )?;
        Ok(Self {
            corners,
            facet_bounds,
            normals,
            sources,
            parent,
            sizes,
            anchors,
            topology,
            min: DVec3::splat(f64::INFINITY),
            max: DVec3::splat(f64::NEG_INFINITY),
            edge_total: 0.0,
            area: 0.0,
            normal_frame_valid: true,
            vertices,
        })
    }

    fn collect_triangles(
        &mut self,
        soup: Soup<'_>,
        affine: DAffine3,
        normal_matrix: Option<DMat3>,
        control: &GeometryControl,
    ) -> Result<(), GeometryStop> {
        let vertices = self.vertices;
        let welded_corners = weld_corners(soup, vertices, control)?;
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
                let first = welded_corners[source * 3 + corner] as usize;
                join_components(&mut self.parent, &mut self.sizes, first, vertex);
                welded[corner] = first;
            }
            let cross = (points[1] - points[0]).cross(points[2] - points[0]);
            let length = cross.length();
            if !length.is_finite() {
                return Err(GeometryStop::Numerical);
            }
            if length <= MIN_DOUBLE_AREA {
                self.topology.add_connector(welded, control)?;
                continue;
            }
            let edge = longest_edge(&points);
            if !(self.edge_total + edge).is_finite() || !(self.area + length * 0.5).is_finite() {
                return Err(GeometryStop::Numerical);
            }
            for point in points {
                self.min = self.min.min(point);
                self.max = self.max.max(point);
            }
            join_components(
                &mut self.parent,
                &mut self.sizes,
                ids[0] as usize,
                ids[1] as usize,
            );
            join_components(
                &mut self.parent,
                &mut self.sizes,
                ids[1] as usize,
                ids[2] as usize,
            );
            self.anchors.push(ids[0] as usize);
            let local_cross = (local[1] - local[0]).cross(local[2] - local[0]);
            let mapped = normal_matrix.and_then(|matrix| mapped_normal(matrix, local_cross));
            self.normal_frame_valid &= mapped.is_some();
            let normal = mapped.unwrap_or(cross / length);
            self.topology.add_kept(welded, &points, normal, control)?;
            self.corners.push(points);
            self.facet_bounds.push((
                points[0].min(points[1]).min(points[2]),
                points[0].max(points[1]).max(points[2]),
            ));
            self.normals.push(normal);
            self.sources.push(
                u32::try_from(source).map_err(|_| control.stop(GeometryStop::ResourceLimit))?,
            );
            self.edge_total += edge;
            self.area += length * 0.5;
        }
        Ok(())
    }

    fn finish(
        self,
        mut allocation: crate::surface::control::GeometryMemory,
        control: &GeometryControl,
    ) -> Result<Option<SurfaceIndex>, GeometryStop> {
        let Self {
            corners,
            facet_bounds,
            normals,
            sources,
            mut parent,
            sizes,
            anchors,
            topology,
            min,
            max,
            edge_total,
            area,
            normal_frame_valid,
            vertices,
        } = self;
        // One box per component, listed in the order of the component's root vertex.
        let mut slot = allocated_vec(vertices, control)?;
        slot.resize(vertices, u32::MAX);
        let mut boxes: Vec<(DVec3, DVec3)> = allocated_vec(corners.len().min(vertices), control)?;
        for (&(low, high), &anchor) in facet_bounds.iter().zip(&anchors) {
            control.charge_operations(1)?;
            let root = root_of(&mut parent, anchor);
            if slot[root] == u32::MAX {
                slot[root] = u32::try_from(boxes.len()).unwrap_or(u32::MAX);
                boxes.push((low, high));
            } else {
                let entry = &mut boxes[slot[root] as usize];
                *entry = (entry.0.min(low), entry.1.max(high));
            }
        }
        let mut components = allocated_vec(boxes.len(), control)?;
        for &found in &slot {
            control.charge_operations(1)?;
            if found != u32::MAX {
                components.push(boxes[found as usize]);
            }
        }
        let extent = max - min;
        if !extent.is_finite() || !extent.length().is_finite() {
            return Err(GeometryStop::Numerical);
        }
        let corner_count = u32::try_from(corners.len()).unwrap_or(u32::MAX);
        let (cell, dims) = bounded_grid(extent, edge_total / f64::from(corner_count));
        let topology = topology.finish(control)?;
        drop(parent);
        drop(sizes);
        // Scratch is dropped; charge resident arrays.
        let resident = corners
            .capacity()
            .saturating_mul(256)
            .saturating_add(topology.vertex_normals.capacity().saturating_mul(16))
            .saturating_add(4096);
        allocation.shrink_to(resident);
        let mut memory = allocated_vec(4, control)?;
        memory.push(allocation);
        let index = SurfaceIndex {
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
            topology,
            surface_area_mm2: area,
            memory,
            query_control: None,
            default_control: GeometryControl::unlimited(),
            normal_frame_valid,
        };
        Ok(Some(index.with_buckets(control)?.with_gaps(control)?))
    }
}

/// For every corner of a readable, included triangle, the vertex that first named that
/// corner's position, in triangle order; other corners keep zero. Sorted on every core
/// rather than hashed one by one.
fn weld_corners(
    soup: Soup<'_>,
    vertices: usize,
    control: &GeometryControl,
) -> Result<Vec<u32>, GeometryStop> {
    let corners = soup.indices.len() / 3 * 3;
    if u32::try_from(corners).is_err() {
        return Err(control.stop(GeometryStop::ResourceLimit));
    }
    let mut named: Vec<([u32; 3], u32)> = allocated_vec(corners, control)?;
    named.par_extend(
        soup.indices
            .par_chunks_exact(3)
            .enumerate()
            .flat_map_iter(|(source, ids)| {
                let included = !ids.iter().any(|&id| soup.is_excluded(id as usize));
                let local = included
                    .then(|| read_triangle(soup.positions, vertices, ids))
                    .flatten();
                local.into_iter().flat_map(move |local| {
                    (0..3).map(move |corner| {
                        #[allow(
                            clippy::cast_possible_truncation,
                            reason = "the coordinate was widened from f32"
                        )]
                        let key = local[corner]
                            .to_array()
                            .map(|value| if value == 0.0 { 0 } else { (value as f32).to_bits() });
                        #[allow(
                            clippy::cast_possible_truncation,
                            reason = "the corner count fits u32"
                        )]
                        let ordinal = (source * 3 + corner) as u32;
                        (key, ordinal)
                    })
                })
            }),
    );
    if let Some(stop) = control.checkpoint() {
        return Err(stop);
    }
    named.par_sort_unstable();
    let mut welded = allocated_vec(corners, control)?;
    welded.resize(corners, 0u32);
    for run in named.chunk_by(|a, b| a.0 == b.0) {
        let first = soup.indices[run[0].1 as usize];
        for &(_, ordinal) in run {
            welded[ordinal as usize] = first;
        }
    }
    Ok(welded)
}

impl SurfaceIndex {
    /// Build the index from `soup` under `affine`; `None` when no kept facet remains.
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
        let normal_matrix = if determinant.is_finite() && determinant != 0.0 {
            let inverse = affine.matrix3.inverse().transpose();
            inverse.is_finite().then_some(inverse)
        } else {
            None
        };
        let vertices = soup.vertex_count();
        let triangles = soup.triangle_count();
        let limits = control.limits();
        if vertices > limits.input_vertices
            || triangles > limits.input_triangles
            || triangles > u32::MAX as usize
        {
            return Err(control.stop(GeometryStop::ResourceLimit));
        }
        // Conservative peak estimate for hash tables, topology and builder storage.
        let bytes = triangles
            .checked_mul(1024)
            .and_then(|n| vertices.checked_mul(256).and_then(|v| n.checked_add(v)))
            .and_then(|n| n.checked_add(4096))
            .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?;
        let allocation = control.reserve(bytes)?;
        let mut state = IndexBuildState::new(vertices, triangles, control)?;
        state.normal_frame_valid = normal_matrix.is_some();
        state.collect_triangles(soup, affine, normal_matrix, control)?;
        if state.corners.is_empty() {
            return Ok(None);
        }
        state.finish(allocation, control)
    }

    fn with_buckets(mut self, control: &GeometryControl) -> Result<Self, GeometryStop> {
        let cells = cell_count(self.dims);
        let bytes = cells
            .checked_add(1)
            .and_then(|n| n.checked_mul(12))
            .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?;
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
                    .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?;
                Ok(())
            })?;
        }
        for slot in 1..counts.len() {
            control.charge_operations(1)?;
            counts[slot] = counts[slot]
                .checked_add(counts[slot - 1])
                .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?;
        }
        let total = counts.last().copied().unwrap_or(0) as usize;
        let resident = control.reserve(
            total
                .checked_add(cells + 1)
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?,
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
            let triangle =
                u32::try_from(triangle).map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
            self.for_each_cell(bounds, control, |cell| {
                let slot = cursor[cell] as usize;
                if let Some(item) = items.get_mut(slot) {
                    *item = triangle;
                }
                cursor[cell] = cursor[cell]
                    .checked_add(1)
                    .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?;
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
                    if occupied
                        && let Some(entry) = flat_index(
                            blocks,
                            [x / COARSE_BLOCK, y / COARSE_BLOCK, z / COARSE_BLOCK],
                        )
                        .and_then(|flat| gaps.get_mut(flat))
                    {
                        *entry = 0;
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
