//! Converts a world-space contact sample to a signed field reading and contact classification.

use glam::Vec3;
use occluview_contact::{ContactReading, interpolate_field_at_triangle};
use occluview_core::SceneMesh;

/// Number of vertex indices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

/// Interpolate the signed field at `world_point` (world space) on `triangle`; `None` if
/// unmeasurable.
pub fn field_value_at(
    signed_mm: &[f32],
    entry: &SceneMesh,
    triangle: usize,
    world_point: Vec3,
) -> Option<f32> {
    let indices = entry.mesh.indices();
    let start = triangle.checked_mul(TRIANGLE_VERTICES)?;
    let end = start.checked_add(TRIANGLE_VERTICES)?;
    let corners = indices.get(start..end)?;
    let position = |index: u32| -> Option<Vec3> {
        let vertex = entry.mesh.vertices().get(index as usize)?;
        Some(
            entry
                .transform
                .transform_point3(Vec3::from_array(vertex.position)),
        )
    };
    let (pa, pb, pc) = (
        position(corners[0])?,
        position(corners[1])?,
        position(corners[2])?,
    );
    let (wa, wb, wc) = barycentric(world_point, pa, pb, pc)?;
    interpolate_field_at_triangle(
        signed_mm,
        indices,
        triangle,
        [f64::from(wa), f64::from(wb), f64::from(wc)],
    )
}

fn barycentric(point: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> {
    if !point.is_finite() {
        return None;
    }
    let v0 = b - a;
    let v1 = c - a;
    let v2 = point - a;
    let d00 = v0.dot(v0);
    let d01 = v0.dot(v1);
    let d11 = v1.dot(v1);
    let d20 = v2.dot(v0);
    let d21 = v2.dot(v1);
    let denominator = d00 * d11 - d01 * d01;
    if !denominator.is_finite() || denominator.abs() <= f32::EPSILON * d00 * d11 {
        return None;
    }
    let along_b = (d11 * d20 - d01 * d21) / denominator;
    let along_c = (d00 * d21 - d01 * d20) / denominator;
    let at_a = 1.0 - along_b - along_c;
    (at_a.is_finite() && along_b.is_finite() && along_c.is_finite())
        .then_some((at_a, along_b, along_c))
}

/// Convert a signed millimeter value into a gap or penetration reading; non-finite
/// values yield `None`.
pub fn reading_of(signed_mm: f32) -> Option<ContactReading> {
    ContactReading::from_signed_mm(signed_mm)
}

#[cfg(test)]
mod tests;
