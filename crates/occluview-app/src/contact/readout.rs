use glam::Vec3;
use occluview_contact::{is_no_contact, ContactReading};
use occluview_core::SceneMesh;

/// Barycentric interpolation of the signed field at `world_point`, which must
/// lie on `triangle` of `entry` as returned by a pick.
///
/// Positions are transformed by `entry.transform` first, so `world_point` is in
/// world space. `None` when the triangle or a corner index is missing, the
/// triangle is degenerate, or no corner with a non-zero weight is measured.
pub(crate) fn field_value_at(
    signed_mm: &[f32],
    entry: &SceneMesh,
    triangle: usize,
    world_point: Vec3,
) -> Option<f32> {
    let indices = entry.mesh.indices();
    let start = triangle.checked_mul(3)?;
    let end = start.checked_add(3)?;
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
    occluview_contact::interpolate_field_at_triangle(
        signed_mm,
        indices,
        triangle,
        [f64::from(wa), f64::from(wb), f64::from(wc)],
    )
}

/// Barycentric coordinates of `point`; `None` for a degenerate triangle.
pub(super) fn barycentric(point: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> {
    let v0 = b - a;
    let v1 = c - a;
    let v2 = point - a;
    let d00 = v0.dot(v0);
    let d01 = v0.dot(v1);
    let d11 = v1.dot(v1);
    let d20 = v2.dot(v0);
    let d21 = v2.dot(v1);
    let denominator = d00 * d11 - d01 * d01;
    if denominator.abs() <= f32::EPSILON {
        return None;
    }
    let along_b = (d11 * d20 - d01 * d21) / denominator;
    let along_c = (d00 * d21 - d01 * d20) / denominator;
    let at_a = 1.0 - along_b - along_c;
    Some((at_a, along_b, along_c))
}

/// Reading at `signed_mm`, or `None` when it is not finite (unmeasured).
pub(crate) fn reading_of(signed_mm: f32) -> Option<ContactReading> {
    if is_no_contact(signed_mm) {
        return None;
    }
    ContactReading::from_signed_mm(signed_mm)
}

#[cfg(test)]
#[path = "readout_tests.rs"]
mod tests;
