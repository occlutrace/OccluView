//! Planar caps for nested cut rims, filled per region by ear clipping with its direct holes.
//!
//! Ear clipping uses the Mapbox earcut algorithm through the `earcutr` crate.

use earcutr::earcut;
use glam::DVec3;

use super::planar_geometry::{
    Point2, loop_self_intersects, loops_cross, point_in_or_on_polygon, signed_polygon_area,
};
use crate::{BridgeSplitError, MeshEditBuffers, MeshEditError};

struct ProjectedLoop {
    source_loop_index: usize,
    vertices: Vec<usize>,
    points: Vec<Point2>,
    signed_area: f64,
}

struct ProjectedLoops {
    valid: Vec<ProjectedLoop>,
    rejected_bounds: Vec<[Point2; 2]>,
}

pub(super) struct CapPlan {
    pub(super) indices: Vec<u32>,
    pub(super) accepted_loop_indices: Vec<usize>,
}

#[derive(Clone, Copy)]
struct ProjectionBasis {
    origin: DVec3,
    normal: DVec3,
    u: DVec3,
    v: DVec3,
}

/// Cap every region, failing if any rim is refused. Caps wind along `expected_normal`.
pub(super) fn triangulate_regions(
    mesh: &MeshEditBuffers,
    loops: &[Vec<usize>],
    expected_normal: DVec3,
) -> Result<CapPlan, BridgeSplitError> {
    triangulate_regions_with_policy(mesh, loops, None, expected_normal, false)
}

/// Cap each region independently, skipping rejected or untriangulable regions.
/// Flagged rims block overlapping regions.
pub(super) fn triangulate_regions_best_effort(
    mesh: &MeshEditBuffers,
    loops: &[Vec<usize>],
    rejected_geometry_flags: &[bool],
    expected_normal: DVec3,
) -> Result<CapPlan, BridgeSplitError> {
    triangulate_regions_with_policy(
        mesh,
        loops,
        Some(rejected_geometry_flags),
        expected_normal,
        true,
    )
}

fn triangulate_regions_with_policy(
    mesh: &MeshEditBuffers,
    loops: &[Vec<usize>],
    rejected_geometry_flags: Option<&[bool]>,
    expected_normal: DVec3,
    best_effort: bool,
) -> Result<CapPlan, BridgeSplitError> {
    if loops.is_empty() {
        return Err(cap_failed("no planar cut loops were provided"));
    }
    let expected_normal = expected_normal
        .try_normalize()
        .ok_or_else(|| cap_failed("separator normal is not normalizable"))?;
    if rejected_geometry_flags.is_some_and(|flags| flags.len() != loops.len()) {
        return Err(cap_failed(
            "rejected cut bounds flags do not match geometry count",
        ));
    }
    let projection = project_loops(
        mesh,
        loops,
        rejected_geometry_flags,
        expected_normal,
        best_effort,
    )?;
    let projected = projection.valid;
    let parents = containment_parents(&projected)?;
    let depths = containment_depths(&parents)?;
    let mut cap_indices = Vec::new();
    let mut accepted_loop_indices = Vec::new();

    for (outer_index, depth) in depths.iter().copied().enumerate() {
        if depth % 2 != 0 {
            continue;
        }
        let outer_bounds = point_bounds(&projected[outer_index].points)?;
        if projection
            .rejected_bounds
            .iter()
            .any(|rejected| bounds_overlap(outer_bounds, *rejected))
        {
            continue;
        }
        let holes: Vec<usize> = parents
            .iter()
            .enumerate()
            .filter_map(|(index, parent)| (*parent == Some(outer_index)).then_some(index))
            .collect();
        match triangulate_region(mesh, &projected, outer_index, &holes, expected_normal) {
            Ok(indices) => {
                cap_indices.extend(indices);
                accepted_loop_indices.push(projected[outer_index].source_loop_index);
                accepted_loop_indices.extend(
                    holes
                        .iter()
                        .map(|&hole_index| projected[hole_index].source_loop_index),
                );
            }
            Err(_) if best_effort => {}
            Err(error) => return Err(error),
        }
    }

    if accepted_loop_indices.is_empty()
        || (!best_effort && accepted_loop_indices.len() != loops.len())
    {
        return Err(cap_failed(
            "no complete planar cap region could be triangulated",
        ));
    }
    Ok(CapPlan {
        indices: cap_indices,
        accepted_loop_indices,
    })
}

fn project_loops(
    mesh: &MeshEditBuffers,
    loops: &[Vec<usize>],
    rejected_geometry_flags: Option<&[bool]>,
    normal: DVec3,
    best_effort: bool,
) -> Result<ProjectedLoops, BridgeSplitError> {
    let seed = if normal.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let u = (seed - normal * seed.dot(normal))
        .try_normalize()
        .ok_or_else(|| cap_failed("separator basis is not normalizable"))?;
    let v = normal.cross(u);
    // A rim already rejected must not place the plane the others are checked against.
    let origin = loops
        .iter()
        .enumerate()
        .filter(|&(index, _)| !rejected_geometry_flags.is_some_and(|flags| flags[index]))
        .flat_map(|(_, ring)| ring.iter())
        .find_map(|&index| mesh.vertices.get(index))
        .map(|vertex| DVec3::from_array(vertex.position.map(f64::from)))
        .ok_or_else(|| cap_failed("planar cut loop has no vertices"))?;

    let basis = ProjectionBasis {
        origin,
        normal,
        u,
        v,
    };
    let mut projected = Vec::with_capacity(loops.len());
    let mut rejected_bounds = Vec::new();
    for (source_loop_index, ring) in loops.iter().enumerate() {
        if rejected_geometry_flags.is_some_and(|flags| flags[source_loop_index]) {
            rejected_bounds.push(rejected_loop_bounds(mesh, ring, basis)?);
            continue;
        }
        match project_loop(mesh, ring, source_loop_index, basis) {
            Ok(loop_data) => projected.push(loop_data),
            Err(_) if best_effort => {
                rejected_bounds.push(rejected_loop_bounds(mesh, ring, basis)?);
            }
            Err(error) => return Err(error),
        }
    }
    if projected.is_empty() {
        return Err(cap_failed("no planar cut loop could be projected"));
    }
    Ok(ProjectedLoops {
        valid: projected,
        rejected_bounds,
    })
}

fn rejected_loop_bounds(
    mesh: &MeshEditBuffers,
    ring: &[usize],
    basis: ProjectionBasis,
) -> Result<[Point2; 2], BridgeSplitError> {
    let points = ring
        .iter()
        .map(|&index| {
            let vertex = mesh
                .vertices
                .get(index)
                .ok_or_else(|| cap_failed("rejected cut rim vertex is out of range"))?;
            let relative = DVec3::from_array(vertex.position.map(f64::from)) - basis.origin;
            Ok([relative.dot(basis.u), relative.dot(basis.v)])
        })
        .collect::<Result<Vec<_>, BridgeSplitError>>()?;
    point_bounds(&points)
}

fn point_bounds(points: &[Point2]) -> Result<[Point2; 2], BridgeSplitError> {
    if points.is_empty() || points.iter().flatten().any(|value| !value.is_finite()) {
        return Err(cap_failed("cut rim has no finite spatial bounds"));
    }
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for point in points {
        for axis in 0..2 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    Ok([min, max])
}

fn bounds_overlap(left: [Point2; 2], right: [Point2; 2]) -> bool {
    (0..2).all(|axis| left[0][axis] <= right[1][axis] && right[0][axis] <= left[1][axis])
}

fn project_loop(
    mesh: &MeshEditBuffers,
    ring: &[usize],
    source_loop_index: usize,
    basis: ProjectionBasis,
) -> Result<ProjectedLoop, BridgeSplitError> {
    if ring.len() < 3 {
        return Err(cap_failed("planar cut loop has fewer than three vertices"));
    }
    // Each rim is judged at its own size; the origin only adds its rounding.
    let tolerance = planar_tolerance(mesh, ring)
        .max(basis.origin.abs().max_element() * 8.0 * f64::from(f32::EPSILON));
    let mut points = Vec::with_capacity(ring.len());
    for &index in ring {
        let vertex = mesh
            .vertices
            .get(index)
            .ok_or_else(|| MeshEditError::MalformedMesh {
                reason: "planar cut loop vertex is out of range".to_string(),
            })?;
        let point = DVec3::from_array(vertex.position.map(f64::from));
        if (point - basis.origin).dot(basis.normal).abs() > tolerance {
            return Err(cap_failed("cut loops are not coplanar"));
        }
        let relative = point - basis.origin;
        points.push([relative.dot(basis.u), relative.dot(basis.v)]);
    }
    let local_points: Vec<Point2> = points
        .iter()
        .map(|point| [point[0] - points[0][0], point[1] - points[0][1]])
        .collect();
    let signed_area = signed_polygon_area(&local_points);
    let scale = local_points
        .iter()
        .map(|point| point[0].abs().max(point[1].abs()))
        .fold(0.0_f64, f64::max);
    if !signed_area.is_finite() || signed_area.abs() <= scale * scale * f64::EPSILON {
        return Err(cap_failed("planar cut loop has zero area"));
    }
    if loop_self_intersects(&points) {
        return Err(cap_failed("planar cut loop is self-crossing"));
    }
    Ok(ProjectedLoop {
        source_loop_index,
        vertices: ring.to_vec(),
        points,
        signed_area,
    })
}

const CONTAINMENT_VERTEX_TEST_BUDGET: u64 = 5_000_000;

fn containment_parents(loops: &[ProjectedLoop]) -> Result<Vec<Option<usize>>, BridgeSplitError> {
    let mut remaining = CONTAINMENT_VERTEX_TEST_BUDGET;
    let mut parents = vec![None; loops.len()];
    for (child_index, child) in loops.iter().enumerate() {
        let sample = child
            .points
            .first()
            .copied()
            .ok_or_else(|| cap_failed("planar cut loop has no containment sample"))?;
        let mut exhausted = false;
        parents[child_index] = loops
            .iter()
            .enumerate()
            .filter(|(parent_index, parent)| {
                if *parent_index == child_index
                    || parent.signed_area.abs() <= child.signed_area.abs()
                {
                    return false;
                }
                let Some(next) = remaining.checked_sub(parent.points.len() as u64) else {
                    exhausted = true;
                    return false;
                };
                remaining = next;
                point_in_or_on_polygon(sample, &parent.points)
            })
            .min_by(|(_, left), (_, right)| {
                left.signed_area.abs().total_cmp(&right.signed_area.abs())
            })
            .map(|(index, _)| index);
        if exhausted {
            return Err(cap_failed(
                "cut loop containment analysis exceeded its work budget",
            ));
        }
    }
    for (first_index, first) in loops.iter().enumerate() {
        for second in &loops[first_index + 1..] {
            if loops_cross(&first.points, &second.points) {
                return Err(cap_failed("cut loops intersect or touch"));
            }
        }
    }
    Ok(parents)
}

fn containment_depths(parents: &[Option<usize>]) -> Result<Vec<usize>, BridgeSplitError> {
    let mut depths = vec![0; parents.len()];
    for (start, depth_slot) in depths.iter_mut().enumerate() {
        let mut current = start;
        let mut seen = Vec::new();
        let mut depth = 0;
        while let Some(parent) = parents[current] {
            if seen.contains(&parent) {
                return Err(cap_failed("planar cut loop containment is cyclic"));
            }
            seen.push(parent);
            depth += 1;
            current = parent;
        }
        *depth_slot = depth;
    }
    Ok(depths)
}

fn triangulate_region(
    mesh: &MeshEditBuffers,
    loops: &[ProjectedLoop],
    outer_index: usize,
    holes: &[usize],
    expected_normal: DVec3,
) -> Result<Vec<u32>, BridgeSplitError> {
    let mut coordinates = Vec::new();
    let mut global_vertices = Vec::new();
    let mut hole_indices = Vec::with_capacity(holes.len());
    append_contour(&loops[outer_index], &mut coordinates, &mut global_vertices);
    for &hole_index in holes {
        hole_indices.push(global_vertices.len());
        append_contour(&loops[hole_index], &mut coordinates, &mut global_vertices);
    }

    let local_indices = earcut::<f64>(&coordinates, &hole_indices, 2)
        .map_err(|_| cap_failed("planar cap triangulation failed"))?;
    let expected_triangles = global_vertices
        .len()
        .checked_add(holes.len().saturating_mul(2))
        .and_then(|count| count.checked_sub(2))
        .ok_or_else(|| cap_failed("planar cap triangle count overflow"))?;
    if local_indices.len() != expected_triangles.saturating_mul(3) {
        return Err(cap_failed("planar cap triangulation was incomplete"));
    }

    let mut indices = Vec::with_capacity(local_indices.len());
    for triangle in local_indices.as_chunks::<3>().0 {
        let mut triangle = [
            *global_vertices
                .get(triangle[0])
                .ok_or_else(|| cap_failed("planar cap referenced a missing rim vertex"))?,
            *global_vertices
                .get(triangle[1])
                .ok_or_else(|| cap_failed("planar cap referenced a missing rim vertex"))?,
            *global_vertices
                .get(triangle[2])
                .ok_or_else(|| cap_failed("planar cap referenced a missing rim vertex"))?,
        ];
        let points = triangle.map(|index| {
            mesh.vertices
                .get(index)
                .map(|vertex| DVec3::from_array(vertex.position.map(f64::from)))
        });
        let [Some(a), Some(b), Some(c)] = points else {
            return Err(cap_failed("planar cap referenced an invalid vertex"));
        };
        let normal = (b - a).cross(c - a);
        if !normal.is_finite() || normal.length_squared() <= 0.0 {
            return Err(cap_failed("planar cap contains a degenerate triangle"));
        }
        if normal.dot(expected_normal) < 0.0 {
            triangle.swap(1, 2);
        }
        indices.extend(
            triangle
                .into_iter()
                .map(|index| {
                    u32::try_from(index).map_err(|_| MeshEditError::MalformedMesh {
                        reason: "planar cap vertex index exceeds u32::MAX".to_string(),
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    Ok(indices)
}

fn append_contour(
    contour: &ProjectedLoop,
    coordinates: &mut Vec<f64>,
    global_vertices: &mut Vec<usize>,
) {
    coordinates.extend(contour.points.iter().flat_map(|[x, y]| [*x, *y]));
    global_vertices.extend(contour.vertices.iter().copied());
}

fn planar_tolerance(mesh: &MeshEditBuffers, ring: &[usize]) -> f64 {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    let mut max_abs = 0.0_f64;
    for &index in ring {
        if let Some(vertex) = mesh.vertices.get(index) {
            let point = DVec3::from_array(vertex.position.map(f64::from));
            min = min.min(point);
            max = max.max(point);
            max_abs = max_abs.max(point.abs().max_element());
        }
    }
    (max - min).length().max(max_abs) * 8.0 * f64::from(f32::EPSILON)
}

fn cap_failed(reason: &str) -> BridgeSplitError {
    BridgeSplitError::CapFailed {
        reason: reason.to_string(),
    }
}
