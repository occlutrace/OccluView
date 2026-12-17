use super::*;
use crate::app::test_support::{point_wheel, raw_input};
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
