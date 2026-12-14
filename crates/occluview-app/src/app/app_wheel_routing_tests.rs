#![expect(clippy::float_cmp)] // A drained wheel must leave the camera height unchanged.

use eframe::egui;
use occluview_core::zoom_factor_from_scroll;

const SCREEN_SIZE: egui::Vec2 = egui::vec2(800.0, 600.0);

pub(super) fn point_wheel(delta: egui::Vec2, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        modifiers,
    }
}

pub(super) fn raw_input(mut events: Vec<egui::Event>) -> egui::RawInput {
    if let Some(modifiers) = events.iter().find_map(|event| match event {
        egui::Event::MouseWheel { modifiers, .. } => Some(*modifiers),
        _ => None,
    }) {
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
    }
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN_SIZE)),
        events,
        ..Default::default()
    }
}

#[test]
fn consumer_wheel_section_drain_prevents_camera_zoom() {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        events: vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 50.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut camera = occluview_core::Camera::default();
    let initial_height = camera.orthographic_height;
    let mut section = None;
    // Starts true so a closure that never runs fails the check below.
    let mut camera_changed = true;

    ctx.run_ui(input, |ui| {
        section = Some(super::disc_frame::section_panel_wheel(
            ui.ctx(),
            true,
            false,
        ));
        camera_changed = super::app_viewport::zoom_camera_from_wheel(
            &mut camera,
            ui.ctx(),
            1.0,
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)),
            egui::pos2(400.0, 300.0),
        );
    })
    .drop_without_applying_deltas();

    assert_eq!(section, Some((0.0, 1.0)));
    assert!(
        !camera_changed,
        "Section must drain the camera's wheel event"
    );
    assert_eq!(camera.orthographic_height, initial_height);
}

#[test]
fn shift_wheel_routes_to_horizontal_tool_input_once() {
    let ctx = egui::Context::default();
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let mut first_frame = None;

    ctx.run_ui(
        raw_input(vec![point_wheel(egui::vec2(0.0, 24.0), shift)]),
        |ui| first_frame = Some(super::app_input::raw_wheel_delta(ui.ctx())),
    )
    .drop_without_applying_deltas();

    let mut second_frame = None;
    ctx.run_ui(raw_input(Vec::new()), |ui| {
        second_frame = Some(super::app_input::raw_wheel_delta(ui.ctx()));
    })
    .drop_without_applying_deltas();

    assert_eq!(first_frame, Some(egui::vec2(24.0, 0.0)));
    assert_eq!(second_frame, Some(egui::Vec2::ZERO));
}

#[test]
fn viewport_wheel_preserves_zoom_factor_direction() {
    let ctx = egui::Context::default();
    let mut zoom_in = None;
    ctx.run_ui(
        raw_input(vec![point_wheel(
            egui::vec2(0.0, 120.0),
            egui::Modifiers::NONE,
        )]),
        |ui| {
            zoom_in = Some(zoom_factor_from_scroll(
                super::app_input::raw_wheel_delta(ui.ctx()).y,
            ));
        },
    )
    .drop_without_applying_deltas();

    let mut zoom_out = None;
    ctx.run_ui(
        raw_input(vec![point_wheel(
            egui::vec2(0.0, -120.0),
            egui::Modifiers::NONE,
        )]),
        |ui| {
            zoom_out = Some(zoom_factor_from_scroll(
                super::app_input::raw_wheel_delta(ui.ctx()).y,
            ));
        },
    )
    .drop_without_applying_deltas();

    assert!(zoom_in.is_some_and(|zoom| zoom < 1.0));
    assert!(zoom_out.is_some_and(|zoom| zoom > 1.0));
}
