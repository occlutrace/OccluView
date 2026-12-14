//! Construction entry point for `SurfaceIndex`: frame mapping, welding, facet
//! filtering, component grouping and the initial allocation. Bucket and gap-map
//! storage are filled by `with_buckets` and `with_gaps` in the parent module.

use std::collections::HashMap;

use glam::{DAffine3, DVec3};

use super::{bounded_grid, mapped_normal, GeometryControl, GeometryStop, Soup, SurfaceIndex, MIN_DOUBLE_AREA};
use crate::surface::control::allocated_vec;
use crate::surface::triangle::{canonical_bits, longest_edge, read_triangle};
use crate::surface::union_find::{join_components, root_of};
use crate::surface::topology::TopologyBuilder;

impl SurfaceIndex {
    /// Weld triangle corners by exact position bits, keep non-degenerate facets, group
    /// connected components, then allocate the cell grid, buckets and coarse gap map.
    /// Returns `None` when no triangle survives preprocessing.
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
        // Scratch is dropped; keep accounting for the arrays that remain resident.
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
}
