//! Pointer and camera arithmetic shared by the Cut View and Bridge Split discs.
//!
//! Provides the per-layer contour tint, the world-space triangle normal and principal-axis
//! frame under a pick, section-panel wheel routing into resize and zoom notches, the camera
//! basis and ray origin, and the on-screen disc placement used by both tools.

use eframe::egui;
use glam::{Vec3, Vec3A};
use occluview_core::{Camera, Scene, SceneMesh, SceneMeshId};

use crate::cut::cut_manipulator::{ArchFrame, DiscPose};
use crate::cut::cut_overlay;
use crate::viewer::{project_world_to_viewport, viewport_ray};

/// Wheel travel in screen pixels per disc-radius notch in Cut View and Bridge Split.
const DISC_WHEEL_PX_PER_NOTCH: f32 = 50.0;

/// Default contour tint for layers without a stored tint.
const DEFAULT_CONTOUR_TINT: [f32; 4] = [0.55, 0.6, 0.68, 1.0];

/// Number of vertex indices that make up one mesh triangle.
const VERTICES_PER_TRIANGLE: usize = 3;

/// Smallest camera orthographic height used as a divisor in points.
const MIN_ORTHOGRAPHIC_HEIGHT: f32 = 1.0e-3;

/// A per-layer contour tint keyed by layer id, shared by the viewport and slice.
pub(super) fn contour_tint(scene: &Scene) -> impl Fn(SceneMeshId) -> egui::Color32 + '_ {
    move |id| {
        let tint = scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == id)
            .map_or(DEFAULT_CONTOUR_TINT, |entry| entry.tint);
        cut_overlay::contour_color(tint)
    }
}

/// World-space normal at `triangle_index`: the transformed sum of the three
/// vertex normals, normalized, `+Y` when that sum is zero-length or
/// non-finite. `None` when the index or a vertex is out of range.
pub(super) fn triangle_world_normal(entry: &SceneMesh, triangle_index: usize) -> Option<Vec3> {
    let base = triangle_index.checked_mul(VERTICES_PER_TRIANGLE)?;
    let end = base.checked_add(VERTICES_PER_TRIANGLE)?;
    let tri = entry.mesh.indices().get(base..end)?;
    let vertices = entry.mesh.vertices();
    let mut sum = Vec3::ZERO;
    for &raw in tri {
        let vertex = vertices.get(raw as usize)?;
        sum += Vec3::from_array(vertex.normal);
    }
    let normal_matrix = entry.transform.matrix3.inverse().transpose();
    let world = normal_matrix * Vec3A::from(sum);
    Some(Vec3::from(world).normalize_or(Vec3::Y))
}

/// Principal-axis frame for the follow orientation; `None` when the mesh has
/// no cached principal frame or a transformed axis is degenerate.
pub(super) fn world_arch_frame(entry: &SceneMesh) -> Option<ArchFrame> {
    let local = entry.mesh.principal_frame_cached()?;
    let centroid = entry.transform.transform_point3(local.centroid);
    let axis0 = entry
        .transform
        .transform_vector3(local.axes[0])
        .normalize_or_zero();
    let axis1 = entry
        .transform
        .transform_vector3(local.axes[1])
        .normalize_or_zero();
    if axis0.length_squared() <= f32::EPSILON || axis1.length_squared() <= f32::EPSILON {
        return None;
    }
    Some(ArchFrame {
        centroid,
        axis0,
        axis1,
    })
}

/// Split raw wheel input over the Section panel into `(resize, zoom)` notches;
/// the command modifier selects resize. Drains the wheel delta only over the
/// panel with a non-zero vertical delta, leaving other input untouched.
pub(super) fn section_panel_wheel(
    ctx: &egui::Context,
    over_section_panel: bool,
    command: bool,
) -> (f32, f32) {
    let raw_scroll = super::wheel_input::raw_wheel_delta(ctx).y;
    if !over_section_panel || raw_scroll == 0.0 {
        return (0.0, 0.0);
    }
    let raw_scroll = super::wheel_input::take_raw_wheel_delta(ctx).y;
    let notches = raw_scroll / DISC_WHEEL_PX_PER_NOTCH;
    if command {
        (notches, 0.0)
    } else {
        (0.0, notches)
    }
}

/// Camera basis and ray origin for one disc frame.
pub(super) struct DiscViewGeometry {
    pub(super) eye: Vec3,
    pub(super) view_dir: Vec3,
    pub(super) camera_up: Vec3,
    pub(super) camera_right: Vec3,
    pub(super) ray_origin: Vec3,
}

/// Camera basis and ray origin. Without a pointer ray from the viewport, the ray
/// origin is the camera eye.
pub(super) fn disc_view_geometry(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pointer: Option<egui::Pos2>,
) -> DiscViewGeometry {
    let view_dir = camera.view_direction();
    let camera_up = camera.view_up();
    let eye = camera.eye();
    DiscViewGeometry {
        eye,
        view_dir,
        camera_up,
        camera_right: view_dir.cross(camera_up).normalize_or_zero(),
        ray_origin: pointer
            .and_then(|point| viewport_ray(camera, viewport_rect, point))
            .map_or(eye, |(origin, _)| origin),
    }
}

/// Projected screen center and screen-space radius of `pose`; `None` center and
/// zero radius when `pose` is absent.
pub(super) fn disc_screen_placement(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pose: Option<DiscPose>,
) -> (Option<egui::Pos2>, f32) {
    let center = pose.and_then(|disc| {
        project_world_to_viewport(camera, viewport_rect, disc.center).map(|(screen, _)| screen)
    });
    let radius = pose.map_or(0.0, |disc| {
        disc.radius_mm * viewport_rect.height().max(1.0)
            / camera.orthographic_height.max(MIN_ORTHOGRAPHIC_HEIGHT)
    });
    (center, radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::app_test_support::{point_wheel, raw_input};
    use crate::app::wheel_input;
    use occluview_core::Mesh;

    #[test]
    fn section_panel_point_wheel_is_one_notch_and_is_drained_before_camera() {
        let ctx = egui::Context::default();
        let key = egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut section = None;
        let mut camera_scroll = None;
        let mut key_still_pressed = false;

        ctx.run_ui(
            raw_input(vec![
                key,
                point_wheel(
                    egui::vec2(0.0, DISC_WHEEL_PX_PER_NOTCH),
                    egui::Modifiers::NONE,
                ),
            ]),
            |ui| {
                section = Some(section_panel_wheel(ui.ctx(), true, false));
                camera_scroll = Some(wheel_input::raw_wheel_delta(ui.ctx()));
                key_still_pressed = ui.ctx().input(|input| input.key_pressed(egui::Key::A));
            },
        )
        .drop_without_applying_deltas();

        assert_eq!(section, Some((0.0, 1.0)));
        assert_eq!(camera_scroll, Some(egui::Vec2::ZERO));
        assert!(
            key_still_pressed,
            "draining wheel input must not steal key input"
        );
    }

    #[test]
    fn section_panel_ctrl_wheel_resizes_instead_of_zooming() {
        let ctx = egui::Context::default();
        let ctrl = egui::Modifiers {
            ctrl: true,
            ..Default::default()
        };
        let mut section = None;
        let mut camera_scroll = None;

        ctx.run_ui(
            raw_input(vec![point_wheel(
                egui::vec2(0.0, DISC_WHEEL_PX_PER_NOTCH),
                ctrl,
            )]),
            |ui| {
                section = Some(section_panel_wheel(ui.ctx(), true, true));
                camera_scroll = Some(wheel_input::raw_wheel_delta(ui.ctx()));
            },
        )
        .drop_without_applying_deltas();

        assert_eq!(section, Some((1.0, 0.0)));
        assert_eq!(camera_scroll, Some(egui::Vec2::ZERO));
    }

    #[test]
    fn triangle_world_normal_rejects_the_largest_triangle_index_without_overflowing() {
        let entry = SceneMesh::new(Mesh::empty());

        assert!(triangle_world_normal(&entry, usize::MAX / VERTICES_PER_TRIANGLE).is_none());
        assert!(triangle_world_normal(&entry, usize::MAX / VERTICES_PER_TRIANGLE + 1).is_none());
    }
}
