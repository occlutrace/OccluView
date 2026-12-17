use glam::Vec3;

use occluview_core::Aabb;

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
    let cam = cut_view_camera(&plane, Aabb::EMPTY);
    assert_eq!(cam.camera_pos, [0.0, 0.0, 100.0]);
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

#[test]
fn slice_basis_falls_back_when_the_up_hint_is_parallel_to_the_normal() {
    let (right, up) = slice_view_basis_with_up(Vec3::Z, Vec3::Z);
    assert!((right.length() - 1.0).abs() < 1e-5, "right={right}");
    assert!((up.length() - 1.0).abs() < 1e-5, "up={up}");
    assert!(right.dot(Vec3::Z).abs() < 1e-5);
    assert!(up.dot(Vec3::Z).abs() < 1e-5);
    assert!(right.dot(up).abs() < 1e-5);
}
