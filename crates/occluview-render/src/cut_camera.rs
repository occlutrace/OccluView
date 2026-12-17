//! Cut-view camera framing and slice basis helpers.

use glam::Vec3;

use occluview_core::Aabb;

use crate::camera::GpuCamera;
use crate::clipping::ClipPlane;

/// Orthographic camera on the cut-away side of `plane`, at the bbox center,
/// framed to `bbox`; an empty bbox returns a fixed camera at `(0, 0, 100)`.
#[must_use]
pub fn cut_view_camera(plane: &ClipPlane, bbox: Aabb) -> GpuCamera {
    if bbox.is_empty() {
        let view =
            glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 100.0), Vec3::ZERO, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 1000.0);
        return GpuCamera::new(view, proj, Vec3::Z, Vec3::new(0.0, 0.0, 100.0));
    }

    let center = bbox.center();
    let normal = Vec3::from_array(plane.normal);

    let half_diag = bbox.half_diagonal().max(1.0);

    let eye_standoff = half_diag * 4.0;
    let eye = center - normal * eye_standoff;

    let up = slice_up_hint(normal);

    let view = glam::camera::rh::view::look_at_mat4(eye, center, up);
    let half_extent = half_diag * 1.2;
    let proj = glam::camera::rh::proj::directx::orthographic(
        -half_extent,
        half_extent,
        -half_extent,
        half_extent,
        0.1,
        eye_standoff * 2.0 + half_diag,
    );

    GpuCamera::new(view, proj, Vec3::new(0.4, 0.8, 0.5), eye)
}

#[must_use]
fn slice_up_hint(normal: Vec3) -> Vec3 {
    if normal.dot(Vec3::Y).abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

/// World-space unit `(right, up)` axes for a view looking along `normal`, matching `look_at_mat4`.
#[must_use]
pub fn slice_view_basis(normal: Vec3) -> (Vec3, Vec3) {
    let forward = normal.normalize_or(Vec3::Y);
    slice_view_basis_with_up(forward, slice_up_hint(forward))
}

/// In-plane axes from `up_hint`; a parallel or degenerate hint falls back to a fixed perpendicular.
#[must_use]
pub fn slice_view_basis_with_up(normal: Vec3, up_hint: Vec3) -> (Vec3, Vec3) {
    let forward = normal.normalize_or(Vec3::Y);
    let projected_up = up_hint - forward * up_hint.dot(forward);
    if projected_up.is_finite() && projected_up.length_squared() > 1.0e-8 {
        let up = projected_up.normalize();
        let right = forward.cross(up).normalize_or(Vec3::X);
        return (right, right.cross(forward).normalize_or(up));
    }

    let fallback_up = slice_up_hint(forward);
    let right = forward.cross(fallback_up).normalize_or(Vec3::X);
    let up = right.cross(forward).normalize_or(Vec3::Y);
    (right, up)
}

/// Camera at `focus` framed to `half_extent`; `scene_extent` sets standoff and far plane.
#[must_use]
pub fn cut_view_camera_focused(
    plane: &ClipPlane,
    focus: Vec3,
    half_extent: f32,
    scene_extent: f32,
) -> GpuCamera {
    let normal = Vec3::from_array(plane.normal).normalize_or(Vec3::Y);
    cut_view_camera_focused_with_up(
        plane,
        focus,
        half_extent,
        scene_extent,
        slice_up_hint(normal),
    )
}

/// Camera at `focus` framed to `half_extent` (min 0.1 mm), `up_hint` in-plane.
#[must_use]
pub fn cut_view_camera_focused_with_up(
    plane: &ClipPlane,
    focus: Vec3,
    half_extent: f32,
    scene_extent: f32,
    up_hint: Vec3,
) -> GpuCamera {
    let normal = Vec3::from_array(plane.normal).normalize_or(Vec3::Y);
    let half_extent = half_extent.max(0.1);
    let scene_extent = scene_extent.max(half_extent);
    let back_off = scene_extent * 2.0 + 1.0;
    let eye = focus - normal * back_off;
    let (_, up) = slice_view_basis_with_up(normal, up_hint);
    let view = glam::camera::rh::view::look_at_mat4(eye, focus, up);
    let far = back_off + 2.0 * scene_extent + 1.0;
    let proj = glam::camera::rh::proj::directx::orthographic(
        -half_extent,
        half_extent,
        -half_extent,
        half_extent,
        0.1,
        far,
    );
    GpuCamera::new(view, proj, Vec3::new(0.4, 0.8, 0.5), eye)
}

#[cfg(test)]
mod tests;
