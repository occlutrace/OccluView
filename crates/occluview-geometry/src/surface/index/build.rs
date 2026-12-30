//! Builds `SurfaceIndex`: frame mapping, welding, facet filtering, component grouping
//! and allocation. Every pass runs on all cores and gives what one pass in triangle order gives.

use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DAffine3, DMat3, DVec3};
use rayon::prelude::*;

use super::{
    CELL_EDGE_FACTOR, CELLS_PER_TRIANGLE, MAX_CELLS, MIN_DOUBLE_AREA, SurfaceIndex, mapped_normal,
};
use crate::surface::components::Joined;
use crate::surface::control::{GeometryControl, GeometryMemory, GeometryStop, allocated_vec};
use crate::surface::grid::{cell_count, grid_dims};
use crate::surface::key_groups::{KeyGroups, Members};
use crate::surface::parallel::{collected, filled};
use crate::surface::soup::Soup;
use crate::surface::topology::{Facets, NOT_KEPT};
use crate::surface::triangle::{longest_edge, read_triangle};

/// Triangles one task charges for at once.
const TASK: usize = 1 << 12;

/// Cell edge and cell counts for facets of this size: the size decides only how fast a query is.
pub(super) fn bounded_grid(extent: DVec3, mean_edge: f64, triangles: usize) -> (f64, [i64; 3]) {
    let diagonal = extent.length().max(1e-3);
    let mut cell = (mean_edge * CELL_EDGE_FACTOR).clamp(1e-3, diagonal);
    let mut dims = grid_dims(extent, cell);
    let most = MAX_CELLS.max(triangles.saturating_mul(CELLS_PER_TRIANGLE));
    while cell_count(dims) > most {
        cell *= 2.0;
        dims = grid_dims(extent, cell);
    }
    (cell, dims)
}

/// What a source triangle is to the index.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Masked out, or a corner is missing or not finite.
    Skipped,
    /// Zero area: joins its neighbours, but is no surface.
    Connector,
    Kept,
}

/// The scan being indexed and the frame it is indexed in.
struct Source<'a> {
    soup: Soup<'a>,
    vertices: usize,
    affine: DAffine3,
    normal_matrix: Option<DMat3>,
}

/// Welded vertices of the scan.
struct Weld {
    /// Welded vertex of every source corner.
    vertex_of: Vec<u32>,
    /// First corner of every welded vertex, ascending.
    first_corner: Vec<u32>,
    corners_at: Members,
}

/// The kept triangles in source order.
struct Kept {
    sources: Vec<u32>,
    /// Kept slot of every source triangle, [`NOT_KEPT`] for the others.
    slot_of: Vec<u32>,
    points: Vec<[DVec3; 3]>,
    bounds: Vec<(DVec3, DVec3)>,
    normals: Vec<DVec3>,
    normal_frame_valid: bool,
}

/// Whole-surface measures, summed in triangle order.
struct Extent {
    min: DVec3,
    max: DVec3,
    edge_total: f64,
    area: f64,
}

fn doubled_area(points: &[DVec3; 3]) -> (DVec3, f64) {
    let cross = (points[1] - points[0]).cross(points[2] - points[0]);
    (cross, cross.length())
}

fn slot_id(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(NOT_KEPT)
}

impl Source<'_> {
    fn local(&self, source: usize) -> Option<[DVec3; 3]> {
        let ids = self.soup.indices.get(source * 3..source * 3 + 3)?;
        read_triangle(self.soup.positions, self.vertices, ids)
    }

    fn mapped(&self, local: [DVec3; 3]) -> [DVec3; 3] {
        local.map(|point| self.affine.transform_point3(point))
    }

    fn role(&self, source: usize, ids: [u32; 3]) -> Result<Role, GeometryStop> {
        if ids.iter().any(|&id| self.soup.is_excluded(id as usize)) {
            return Ok(Role::Skipped);
        }
        let Some(local) = self.local(source) else {
            return Ok(Role::Skipped);
        };
        let points = self.mapped(local);
        let (_, length) = doubled_area(&points);
        if points.iter().any(|point| !point.is_finite()) || !length.is_finite() {
            return Err(GeometryStop::Numerical);
        }
        Ok(if length <= MIN_DOUBLE_AREA {
            Role::Connector
        } else {
            Role::Kept
        })
    }

    fn roles(&self, control: &GeometryControl) -> Result<Vec<Role>, GeometryStop> {
        let triangles = self.soup.indices.as_chunks::<3>().0;
        let mut roles =
            filled(triangles.len(), Role::Skipped).map_err(|stop| control.stop(stop))?;
        roles
            .par_chunks_mut(TASK)
            .zip(triangles.par_chunks(TASK))
            .enumerate()
            .try_for_each(|(task, (roles, triangles))| {
                let mut read = 0;
                for (slot, (role, &ids)) in roles.iter_mut().zip(triangles).enumerate() {
                    *role = self.role(task * TASK + slot, ids)?;
                    read += u64::from(*role != Role::Skipped);
                }
                // A triangle, and for a readable one its three corners and three edges.
                control.charge_operations(triangles.len() as u64 + read * 6)
            })?;
        Ok(roles)
    }

    /// Weld the corners of every readable triangle by exact position; both zeros are one.
    fn weld(&self, roles: &[Role], control: &GeometryControl) -> Result<Weld, GeometryStop> {
        let key = |corner: usize| {
            if roles[corner / 3] == Role::Skipped {
                return None;
            }
            let at = self.soup.indices[corner] as usize * 3;
            let point = self.soup.positions.get(at..at + 3)?;
            let bits = |value: f32| if value == 0.0 { 0 } else { value.to_bits() };
            Some([bits(point[0]), bits(point[1]), bits(point[2])])
        };
        let refused = |stop| control.checkpoint().unwrap_or_else(|| control.stop(stop));
        let groups = KeyGroups::build(roles.len() * 3, key, || control.checkpoint().is_some())
            .map_err(refused)?;
        let corners_at = groups.members().map_err(refused)?;
        let (first_corner, vertex_of) = groups.into_first_and_groups();
        Ok(Weld {
            vertex_of,
            first_corner,
            corners_at,
        })
    }

    fn kept(&self, roles: &[Role], control: &GeometryControl) -> Result<Kept, GeometryStop> {
        let mut sources: Vec<u32> = allocated_vec(roles.len(), control)?;
        let mut slot_of = allocated_vec(roles.len(), control)?;
        for (source, &role) in roles.iter().enumerate() {
            if role == Role::Kept {
                slot_of.push(slot_id(sources.len()));
                sources.push(slot_id(source));
            } else {
                slot_of.push(NOT_KEPT);
            }
        }
        let local = |&source: &u32| self.local(source as usize).unwrap_or([DVec3::NAN; 3]);
        let points = collected(
            sources.par_iter().map(|source| self.mapped(local(source))),
            control,
        )?;
        let framed = AtomicBool::new(self.normal_matrix.is_some());
        let normal = |(source, points): (&u32, &[DVec3; 3])| {
            let (local_cross, _) = doubled_area(&local(source));
            let mapped = self
                .normal_matrix
                .and_then(|matrix| mapped_normal(matrix, local_cross));
            mapped.unwrap_or_else(|| {
                framed.store(false, Ordering::Relaxed);
                let (cross, length) = doubled_area(points);
                cross / length
            })
        };
        let normals = collected(sources.par_iter().zip(&points).map(normal), control)?;
        let bounds = collected(
            points.par_iter().map(|points| {
                (
                    points[0].min(points[1]).min(points[2]),
                    points[0].max(points[1]).max(points[2]),
                )
            }),
            control,
        )?;
        Ok(Kept {
            sources,
            slot_of,
            points,
            bounds,
            normals,
            normal_frame_valid: framed.into_inner(),
        })
    }
}

impl Kept {
    fn extent(&self, control: &GeometryControl) -> Result<Extent, GeometryStop> {
        // The sums keep triangle order: another order would round differently.
        let measures = collected(
            self.points.par_iter().map(|points| {
                let (_, length) = doubled_area(points);
                (longest_edge(points), length * 0.5)
            }),
            control,
        )?;
        let (mut edge_total, mut area) = (0.0, 0.0);
        for (edge, half) in measures {
            edge_total += edge;
            area += half;
        }
        if !f64::is_finite(edge_total) || !f64::is_finite(area) {
            return Err(GeometryStop::Numerical);
        }
        let everywhere = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        let (min, max) = self
            .bounds
            .par_iter()
            .copied()
            .reduce(|| everywhere, |a, b| (a.0.min(b.0), a.1.max(b.1)));
        let extent = max - min;
        if !extent.is_finite() || !extent.length().is_finite() {
            return Err(GeometryStop::Numerical);
        }
        Ok(Extent {
            min,
            max,
            edge_total,
            area,
        })
    }

    fn finish(
        self,
        source: &Source<'_>,
        weld: Weld,
        mut allocation: GeometryMemory,
        control: &GeometryControl,
    ) -> Result<SurfaceIndex, GeometryStop> {
        let extent = self.extent(control)?;
        let corner_count = u32::try_from(self.points.len()).unwrap_or(u32::MAX);
        let (cell, dims) = bounded_grid(
            extent.max - extent.min,
            extent.edge_total / f64::from(corner_count),
            self.points.len(),
        );
        let joined = Joined {
            indices: source.soup.indices,
            input_vertices: source.vertices,
            vertex_of: &weld.vertex_of,
            first_corner: &weld.first_corner,
            slot_of: &self.slot_of,
            sources: &self.sources,
            facet_bounds: &self.bounds,
        };
        let facets = Facets {
            vertex_of: &weld.vertex_of,
            corners_at: &weld.corners_at,
            vertices: weld.first_corner.len(),
            slot_of: &self.slot_of,
            sources: &self.sources,
            points: &self.points,
            normals: &self.normals,
        };
        let (components, topology) =
            rayon::join(|| joined.bounds(control), || facets.topology(control));
        let (components, topology) = (components?, topology?);
        drop(weld);
        // Scratch is dropped; charge resident arrays.
        let resident = self
            .points
            .capacity()
            .saturating_mul(256)
            .saturating_add(topology.vertex_normals.capacity().saturating_mul(16))
            .saturating_add(4096);
        allocation.shrink_to(resident);
        let mut memory = allocated_vec(4, control)?;
        memory.push(allocation);
        let index = SurfaceIndex {
            corners: self.points,
            facet_bounds: self.bounds,
            normals: self.normals,
            sources: self.sources,
            min: extent.min,
            max: extent.max,
            cell,
            dims,
            starts: Vec::new(),
            items: Vec::new(),
            blocks: [1; 3],
            gaps: Vec::new(),
            components,
            topology,
            surface_area_mm2: extent.area,
            memory,
            query_control: None,
            default_control: GeometryControl::unlimited(),
            normal_frame_valid: self.normal_frame_valid,
        };
        index.with_buckets(control)?.with_gaps(control)
    }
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
        // Conservative peak estimate for the sorting table, topology and builder storage.
        let bytes = triangles
            .checked_mul(1024)
            .and_then(|n| vertices.checked_mul(256).and_then(|v| n.checked_add(v)))
            .and_then(|n| n.checked_add(4096))
            .ok_or_else(|| control.stop(GeometryStop::ResourceLimit))?;
        let allocation = control.reserve(bytes)?;
        control.charge_operations(vertices as u64 * 2)?;
        let source = Source {
            soup,
            vertices,
            affine,
            normal_matrix,
        };
        let roles = source.roles(control)?;
        if !roles.contains(&Role::Kept) {
            return Ok(None);
        }
        let weld = source.weld(&roles, control)?;
        let kept = source.kept(&roles, control)?;
        drop(roles);
        kept.finish(&source, weld, allocation, control).map(Some)
    }
}
