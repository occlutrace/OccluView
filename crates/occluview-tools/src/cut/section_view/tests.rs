//! Tests for passive Section view pose tracking.

use super::*;

fn frame(center: Vec3, radius_mm: f32) -> SectionViewFrame {
    SectionViewFrame {
        pose: DiscPose {
            center,
            plane_normal: Vec3::Z,
            radius_mm,
        },
        normal: Vec3::Z,
    }
}

#[test]
fn passive_section_tracks_external_pose_without_owning_a_manipulator() {
    let mut view = SectionView::default();
    let first = frame(Vec3::ZERO, 4.0);
    assert!(view.sync(Some(first)));
    assert!(
        view.slice_visible(),
        "Lines mode is live without a GPU render"
    );
    assert_eq!(view.frame(), Some(first));

    let moved = frame(Vec3::new(1.0, 0.0, 0.0), 4.0);
    assert!(view.sync(Some(moved)));
    assert_eq!(view.frame(), Some(moved));
}

#[test]
fn passive_section_clears_its_pose_when_the_owner_has_none() {
    let mut view = SectionView::default();
    view.sync(Some(frame(Vec3::ZERO, 4.0)));
    assert!(view.sync(None));
    assert!(!view.slice_visible());
    assert!(view.frame().is_none());
}

#[test]
fn section_basis_follows_primary_camera_axes() {
    let main_view = SectionMainView {
        right: -Vec3::X,
        up: Vec3::Y,
    };
    let basis = main_view.slice_basis(Vec3::Z);

    assert!((basis.right + Vec3::X).length() < 1.0e-5);
    assert!((basis.up - Vec3::Y).length() < 1.0e-5);
    assert!(basis.right.dot(Vec3::Z).abs() < 1.0e-5);
    assert!(basis.up.dot(Vec3::Z).abs() < 1.0e-5);
}

#[test]
fn mesh_section_requeues_the_same_panel_render_after_camera_rotation() {
    let mut view = SectionView::default();
    view.sync(Some(frame(Vec3::ZERO, 4.0)));
    view.set_display_mode(SectionDisplay::Mesh);
    assert!(view.needs_render());
    let _ = view.take_needs_render();

    let rotated = SectionMainView {
        right: Vec3::Y,
        up: Vec3::X,
    };
    assert!(view.sync_main_view(rotated));
    assert!(view.needs_render());
}

#[test]
fn switching_back_to_lines_drops_a_pending_mesh_render() {
    let mut view = SectionView::default();
    view.sync(Some(frame(Vec3::ZERO, 4.0)));
    view.set_display_mode(SectionDisplay::Mesh);
    assert!(view.needs_render());
    view.set_display_mode(SectionDisplay::Lines);
    assert!(!view.needs_render());
    assert!(!view.wants_offscreen_slice());
}

#[test]
fn non_finite_poses_cannot_make_a_section_frame() {
    let valid = DiscPose {
        center: Vec3::ZERO,
        plane_normal: Vec3::Z,
        radius_mm: 4.0,
    };
    assert!(SectionViewFrame::new(valid, Vec3::Z).is_some());
    for broken in [
        DiscPose {
            center: Vec3::NAN,
            ..valid
        },
        DiscPose {
            plane_normal: Vec3::ZERO,
            ..valid
        },
        DiscPose {
            radius_mm: f32::INFINITY,
            ..valid
        },
    ] {
        assert!(SectionViewFrame::new(broken, Vec3::Z).is_none());
    }
    assert!(SectionViewFrame::new(valid, Vec3::NAN).is_none());
}

#[test]
fn clearing_the_pose_in_mesh_mode_cancels_a_pending_slice() {
    let mut view = SectionView::default();
    view.sync(Some(frame(Vec3::ZERO, 4.0)));
    view.set_display_mode(SectionDisplay::Mesh);
    assert!(view.needs_render());
    view.sync(None);
    assert!(!view.needs_render(), "no frame means no slice to render");
    assert!(!view.slice_visible());
}

#[test]
fn slice_storage_requires_a_live_mesh_frame() {
    let ctx = egui::Context::default();
    let image = egui::ColorImage::filled([2, 2], egui::Color32::WHITE);
    let mut view = SectionView::default();
    view.sync(Some(frame(Vec3::ZERO, 4.0)));
    let cam = view.live_cam().expect("live section camera");
    view.store_slice(&ctx, image.clone(), cam);
    assert!(
        !view.slice_ready(),
        "a Lines-mode section must not accept a mesh slice"
    );
    view.set_display_mode(SectionDisplay::Mesh);
    view.store_slice(&ctx, image.clone(), cam);
    assert!(view.slice_visible());

    view.sync(None);
    view.store_slice(&ctx, image, cam);
    assert!(
        !view.slice_visible(),
        "a render that lands after the pose cleared must be dropped"
    );
}

#[test]
fn audit_tools_120_1_slice_zoom_anchors_cursor_at_clamped_min_extent() {
    use crate::cut::cut_ruler::{SlicePlaneMap, section_image_rect_for};

    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 820.0));
    let image = section_image_rect_for(viewport).expect("panel fits");
    let cursor = image.center() + egui::vec2(70.0, -40.0);
    let mut view = SectionView::default();
    view.sync(Some(frame(Vec3::ZERO, 0.5)));
    assert!(
        view.sync_main_view(SectionMainView {
            right: Vec3::X,
            up: Vec3::Y,
        }),
        "the first main-view sync selects an in-plane basis"
    );
    let before = view.live_cam().expect("live section camera");
    let world =
        SlicePlaneMap::new_with_basis(before, image, view.slice_basis()).panel_to_world(cursor);

    assert!(view.zoom_at_cursor(viewport, Some(cursor), 100.0));

    let after = view.live_cam().expect("zoomed section camera");
    let projected =
        SlicePlaneMap::new_with_basis(after, image, view.slice_basis()).world_to_panel(world);
    assert!(
        (projected - cursor).length() < 0.01,
        "cursor point drifted to {projected:?} from {cursor:?}"
    );
}

#[test]
fn audit_tools_120_3_section_frame_rejects_non_positive_radius() {
    let valid = DiscPose {
        center: Vec3::ZERO,
        plane_normal: Vec3::Z,
        radius_mm: 4.0,
    };
    for radius_mm in [0.0_f32, -1.0] {
        assert!(
            SectionViewFrame::new(DiscPose { radius_mm, ..valid }, Vec3::Z).is_none(),
            "radius {radius_mm} is not a valid disc"
        );
    }
}
