//! Converts a world-space contact sample to a signed field reading and contact classification.

use glam::Vec3;
use occluview_contact::{ContactReading, interpolate_field_at_triangle};
use occluview_core::SceneMesh;
use occluview_geometry::triangle_barycentric_weights;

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
    let weights = triangle_barycentric_weights(
        world_point.as_dvec3(),
        [pa.as_dvec3(), pb.as_dvec3(), pc.as_dvec3()],
    )?;
    interpolate_field_at_triangle(signed_mm, indices, triangle, weights)
}

/// Convert a signed millimeter value into a gap or penetration reading; non-finite
/// values yield `None`.
pub fn reading_of(signed_mm: f32) -> Option<ContactReading> {
    ContactReading::from_signed_mm(signed_mm)
}

#[cfg(test)]
mod tests;
