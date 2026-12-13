//! Orthographic cameras for the cut view. Fixed view and projection fitted to
//! the cross-section; not steerable, unlike the orbital
//! [`occluview_core::Camera`].

use crate::camera::GpuCamera;
use crate::clipping::ClipPlane;
use glam::Vec3;
use occluview_core::Aabb;

/// Builds an orthographic camera along the plane normal at the bbox center,
/// framed to the projected cross-section.
#[must_use]
pub fn cut_view_camera(plane: &ClipPlane, bbox: Aabb) -> GpuCamera {
    if bbox.is_empty() {
        // Empty bbox: default camera, renders nothing.
        let view =
            glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 100.0), Vec3::ZERO, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 1000.0);
        return GpuCamera::new(view, proj, Vec3::Z, Vec3::new(0.0, 0.0, 100.0));
    }

    let center = bbox.center();
    let normal = Vec3::from_array(plane.normal);

    // Half-diagonal bounds the section without projecting corners.
    let half_diag = bbox.half_diagonal().max(1.0);

    // Look into the cut from the cut-away side.
    let eye_standoff = half_diag * 4.0;
    let eye = center - normal * eye_standoff;

    // Non-parallel up vector.
    let up = if normal.dot(Vec3::Y).abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::Z
    };

    let view = glam::camera::rh::view::look_at_mat4(eye, center, up);
    // 20% margin so the section fits.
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

/// World-space up hint: `+Y`, or `+Z` when the normal is near-vertical.
#[must_use]
fn slice_up_hint(normal: Vec3) -> Vec3 {
    if normal.dot(Vec3::Y).abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

/// World-space `(right, up)` axes for a plane normal, matching the basis
/// `look_at_mat4` induces when the eye looks along `normal`. Point `p` on the
/// section projects to offsets `(right · (p - focus), up · (p - focus))` in mm.
#[must_use]
pub fn slice_view_basis(normal: Vec3) -> (Vec3, Vec3) {
    let forward = normal.normalize_or(Vec3::Y);
    slice_view_basis_with_up(forward, slice_up_hint(forward))
}

/// In-plane axes for a section with the supplied world-space up hint, which is
/// projected into the plane. A fixed fallback keeps a degenerate hint from
/// producing NaNs.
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

/// Builds the focused cut camera along the normal at `focus`, framed to
/// `half_extent` on each side. `scene_extent` is the mesh half-diagonal, which
/// sizes the standoff and far plane.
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

/// Focused camera with an explicit in-plane up direction. Pass the basis that
/// drew the section contour so image and contour align.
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
    // Stand off past the whole mesh so the section face is nearest.
    let back_off = scene_extent * 2.0 + 1.0;
    let eye = focus - normal * back_off;
    let (_, up) = slice_view_basis_with_up(normal, up_hint);
    let view = glam::camera::rh::view::look_at_mat4(eye, focus, up);
    // Far spans the eye to the far side of the kept half.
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
mod tests {
    use super::*;

    fn unit_bbox() -> Aabb {
        Aabb::from_min_max(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0))
    }

    #[test]
    fn cut_camera_eye_stands_off_on_the_cut_away_side() {
        let bbox = unit_bbox();
        let half_diag = bbox.half_diagonal().max(1.0);
        for normal in [Vec3::Z, Vec3::Y] {
            let plane = ClipPlane::new(normal.to_array(), 0.0);
            let cam = cut_view_camera(&plane, bbox);
            let expected = bbox.center() - normal * half_diag * 4.0;
            let eye = Vec3::from_array(cam.camera_pos);
            assert!(
                (eye - expected).length() < 1.0e-4,
                "eye {eye} should sit at {expected} for normal {normal}"
            );
        }
    }

    #[test]
    fn cut_camera_empty_bbox_does_not_panic() {
        let plane = ClipPlane::new([0.0, 1.0, 0.0], 0.0);
        let _ = cut_view_camera(&plane, Aabb::EMPTY);
    }

    #[test]
    fn focused_camera_eye_sits_on_the_cut_away_side() {
        let plane = ClipPlane::new([1.0, 0.0, 0.0], 0.0);
        let focus = Vec3::new(0.0, 0.0, 0.0);
        let cam = cut_view_camera_focused(&plane, focus, 2.0, 10.0);
        let eye = Vec3::from_array(cam.camera_pos);
        assert!(
            (eye - focus).dot(Vec3::X) < 0.0,
            "slice eye must be on the cut-away (-normal) side, got {eye}"
        );
    }

    #[test]
    fn slice_basis_is_orthonormal_and_spans_the_plane() {
        for normal in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(0.0, 0.98, 0.2),
        ] {
            let n = normal.normalize();
            let (right, up) = slice_view_basis(n);
            assert!((right.length() - 1.0).abs() < 1e-5, "right unit for {n}");
            assert!((up.length() - 1.0).abs() < 1e-5, "up unit for {n}");
            assert!(right.dot(n).abs() < 1e-5, "right in plane for {n}");
            assert!(up.dot(n).abs() < 1e-5, "up in plane for {n}");
            assert!(right.dot(up).abs() < 1e-5, "right perp up for {n}");
        }
    }

    #[test]
    fn custom_up_rotates_the_section_basis_without_leaving_the_plane() {
        let (right, up) = slice_view_basis_with_up(Vec3::Z, Vec3::X);
        assert!((right - Vec3::Y).length() < 1e-5, "right={right}");
        assert!((up - Vec3::X).length() < 1e-5, "up={up}");
        assert!(right.dot(Vec3::Z).abs() < 1e-5);
        assert!(up.dot(Vec3::Z).abs() < 1e-5);
    }
}
