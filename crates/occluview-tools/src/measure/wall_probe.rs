//! Wall-thickness probe against a scene mesh along the inward surface normal.

use glam::{Vec3, Vec3A};
use occluview_core::SceneMesh;
use occluview_geometry::{DUPLICATE_NORMAL_DOT, triangle_barycentric_weights};

use crate::measure::tool::{ThicknessProbe, ThicknessReading};

/// Ignore hits this close to the probe origin (mm), so entry neighbours are not exits.
const SELF_HIT_EPS_MM: f32 = 1.0e-3;

/// Number of vertices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

/// A facet narrower than this many coordinate rounding steps has no direction of its own; wider
/// than that, the rounding error of its normal stays under about six degrees.
const RESOLVED_FACET_STEPS: f64 = 10.0;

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
    let (normal, face) = surface_normal_at(entry, tri, &world, point)?;
    // Stored normals may be inverted as a whole. They then point the ray out of the part, so
    // a miss along normals that oppose the face is tried again along the face.
    let exit = nearest_exit(entry, triangle_index, point, -normal).or_else(|| {
        (normal.dot(face) < 0.0)
            .then(|| nearest_exit(entry, triangle_index, point, -face))
            .flatten()
    });
    let reading = match exit {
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

/// Interpolated world-space normal at `point`, falling back to the face normal, and the face
/// normal itself; `None` when the face is degenerate.
fn surface_normal_at(
    entry: &SceneMesh,
    tri: &[u32],
    world: &[Vec3; TRIANGLE_VERTICES],
    point: Vec3,
) -> Option<(Vec3, Vec3)> {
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
        return Some((face, face));
    }
    // Stored normals can cancel or be fabricated; a resolved face decides when they lie along it.
    if facet_direction_is_resolved(world) && interpolated.dot(face).abs() < DUPLICATE_NORMAL_DOT {
        return Some((face, face));
    }
    Some((interpolated, face))
}

/// Whether a facet is wide enough for its corners to fix its direction: its width is above
/// [`RESOLVED_FACET_STEPS`] rounding steps of its coordinates.
fn facet_direction_is_resolved(world: &[Vec3; TRIANGLE_VERTICES]) -> bool {
    let [a, b, c] = world.map(Vec3::as_dvec3);
    let twice_area = (b - a).cross(c - a).length();
    let longest = (b - a).length().max((c - b).length()).max((a - c).length());
    let magnitude = world
        .iter()
        .map(|corner| corner.abs().max_element())
        .fold(0.0_f32, f32::max);
    twice_area > RESOLVED_FACET_STEPS * f64::from(magnitude * f32::EPSILON) * longest
}

/// Barycentric weights of `point`, clamped and renormalized; equal thirds if degenerate.
#[allow(
    clippy::cast_possible_truncation,
    reason = "clamped weights are normalized to [0, 1] before narrowing to f32"
)]
fn barycentric_weights(
    point: Vec3,
    corner_a: Vec3,
    corner_b: Vec3,
    corner_c: Vec3,
) -> [f32; TRIANGLE_VERTICES] {
    let Some(weights) = triangle_barycentric_weights(
        point.as_dvec3(),
        [
            corner_a.as_dvec3(),
            corner_b.as_dvec3(),
            corner_c.as_dvec3(),
        ],
    ) else {
        return [DEGENERATE_WEIGHT; TRIANGLE_VERTICES];
    };
    let clamped = weights.map(|weight| weight.clamp(0.0, 1.0));
    let sum = clamped[0] + clamped[1] + clamped[2];
    if !sum.is_finite() || sum <= f64::from(f32::EPSILON) {
        return [DEGENERATE_WEIGHT; TRIANGLE_VERTICES];
    }
    clamped.map(|weight| (weight / sum) as f32)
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
