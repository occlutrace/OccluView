//! Wall-thickness probe against a scene mesh along the inward surface normal.

use glam::{Vec3, Vec3A};
use occluview_core::SceneMesh;
use occluview_geometry::{DUPLICATE_NORMAL_DOT, facet_contributes_normal};

use crate::measure::tool::{ThicknessProbe, ThicknessReading};

/// Ignore hits this close to the probe origin (mm), so entry neighbours are not exits.
const SELF_HIT_EPS_MM: f32 = 1.0e-3;

/// Number of vertices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

/// Equal barycentric weight assigned to a degenerate triangle.
const DEGENERATE_WEIGHT: f32 = 1.0 / 3.0;

/// Wall thickness at `point` on `triangle_index`.
pub fn probe_wall_thickness(
    entry: &SceneMesh,
    triangle_index: usize,
    point: Vec3,
) -> Option<ThicknessProbe> {
    if !point.is_finite() {
        return None;
    }
    let base = triangle_index.checked_mul(TRIANGLE_VERTICES)?;
    let end = base.checked_add(TRIANGLE_VERTICES)?;
    let tri = entry.mesh.indices().get(base..end)?;
    let world = world_triangle(entry, tri)?;
    let inward = -surface_normal_at(entry, tri, &world, point)?;
    let reading = match nearest_exit(entry, triangle_index, point, inward) {
        Some((thickness_mm, exit)) => ThicknessReading::Wall { exit, thickness_mm },
        None => ThicknessReading::Open,
    };
    Some(ThicknessProbe {
        entry: point,
        reading,
    })
}

/// The three world-space corners of an index triple, or `None` on a broken index.
fn world_triangle(entry: &SceneMesh, tri: &[u32]) -> Option<[Vec3; TRIANGLE_VERTICES]> {
    let vertices = entry.mesh.vertices();
    let mut out = [Vec3::ZERO; TRIANGLE_VERTICES];
    for (corner, &raw) in out.iter_mut().zip(tri) {
        let vertex = vertices.get(raw as usize)?;
        *corner = entry
            .transform
            .transform_point3(Vec3::from_array(vertex.position));
    }
    Some(out)
}

/// Interpolated world-space normal at `point`, falling back to the face normal;
/// `None` when the face is degenerate.
fn surface_normal_at(
    entry: &SceneMesh,
    tri: &[u32],
    world: &[Vec3; TRIANGLE_VERTICES],
    point: Vec3,
) -> Option<Vec3> {
    let cross = (world[1] - world[0]).cross(world[2] - world[0]);
    let mut face = cross.normalize_or_zero();
    if !face.is_finite() || face.length_squared() <= 0.5 {
        return None;
    }
    // A mirrored transform reverses the world winding; flip the face fallback to match the
    // inverse-transpose direction used for stored vertex normals.
    if entry.transform.matrix3.determinant() < 0.0 {
        face = -face;
    }
    let vertices = entry.mesh.vertices();
    let weights = barycentric_weights(point, world[0], world[1], world[2]);
    let mut local = Vec3::ZERO;
    for (&raw, &weight) in tri.iter().zip(&weights) {
        local += Vec3::from_array(vertices.get(raw as usize)?.normal) * weight;
    }
    let normal_matrix = entry.transform.matrix3.inverse().transpose();
    let interpolated = Vec3::from(normal_matrix * Vec3A::from(local)).normalize_or_zero();
    if !interpolated.is_finite() || interpolated.length_squared() <= 0.5 {
        return Some(face);
    }
    // Stored normals can cancel or be fabricated; a proper face decides when they lie along it.
    let longest_sq = (world[1] - world[0])
        .length_squared()
        .max((world[2] - world[1]).length_squared())
        .max((world[0] - world[2]).length_squared());
    if facet_contributes_normal(longest_sq, cross.length_squared())
        && interpolated.dot(face).abs() < DUPLICATE_NORMAL_DOT
    {
        return Some(face);
    }
    Some(interpolated)
}

/// Barycentric weights of `point`, clamped and renormalized; equal thirds if degenerate.
fn barycentric_weights(
    point: Vec3,
    corner_a: Vec3,
    corner_b: Vec3,
    corner_c: Vec3,
) -> [f32; TRIANGLE_VERTICES] {
    let edge0 = corner_b - corner_a;
    let edge1 = corner_c - corner_a;
    let to_point = point - corner_a;
    let d00 = edge0.dot(edge0);
    let d01 = edge0.dot(edge1);
    let d11 = edge1.dot(edge1);
    let d20 = to_point.dot(edge0);
    let d21 = to_point.dot(edge1);
    let denom = d00 * d11 - d01 * d01;
    if !denom.is_finite() || denom.abs() <= f32::EPSILON * d00 * d11 {
        return [DEGENERATE_WEIGHT; TRIANGLE_VERTICES];
    }
    let weight_b = ((d11 * d20 - d01 * d21) / denom).clamp(0.0, 1.0);
    let weight_c = ((d00 * d21 - d01 * d20) / denom).clamp(0.0, 1.0);
    let weight_a = (1.0 - weight_b - weight_c).clamp(0.0, 1.0);
    let sum = weight_a + weight_b + weight_c;
    if !sum.is_finite() || sum <= f32::EPSILON {
        return [DEGENERATE_WEIGHT; TRIANGLE_VERTICES];
    }
    [weight_a / sum, weight_b / sum, weight_c / sum]
}

/// Nearest exit along `direction` past the entry triangle and `SELF_HIT_EPS_MM`.
fn nearest_exit(
    entry: &SceneMesh,
    origin_triangle: usize,
    origin: Vec3,
    direction: Vec3,
) -> Option<(f32, Vec3)> {
    // Step in the BVH's local frame; world-space rounding can put the ray behind its entry wall.
    let inverse = entry.transform.inverse();
    let local_direction = inverse.transform_vector3(direction);
    if !local_direction.is_finite() || local_direction.length_squared() <= f32::EPSILON {
        return None;
    }
    let base = origin_triangle.checked_mul(TRIANGLE_VERTICES)?;
    let tri = entry
        .mesh
        .indices()
        .get(base..base.checked_add(TRIANGLE_VERTICES)?)?;
    let vertices = entry.mesh.vertices();
    let corner = |index: u32| {
        vertices
            .get(index as usize)
            .map(|vertex| Vec3::from_array(vertex.position).as_dvec3())
    };
    let a = corner(tri[0])?;
    let normal = (corner(tri[1])? - a)
        .cross(corner(tri[2])? - a)
        .normalize_or_zero();
    if !normal.is_finite() || normal.length_squared() <= f64::EPSILON {
        return None;
    }
    let local_hit = inverse.transform_point3(origin).as_dvec3();
    let on_plane = local_hit - normal * (local_hit - a).dot(normal);
    let local_origin =
        (on_plane + local_direction.as_dvec3() * f64::from(SELF_HIT_EPS_MM)).as_vec3();
    let (triangle, local_point) =
        entry
            .mesh
            .pick_ray_local(local_origin, local_direction, |_| true)?;
    if triangle == origin_triangle {
        return None;
    }
    let exit = entry.transform.transform_point3(local_point);
    let distance = (exit - origin).dot(direction);
    (distance > SELF_HIT_EPS_MM).then_some((distance, exit))
}

#[cfg(test)]
mod tests;
