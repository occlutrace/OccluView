//! Section panel drag gesture.

#![allow(
    clippy::expect_used,
    clippy::many_single_char_names,
    reason = "panel tests unwrap fixtures and mirror layout geometry parameters"
)]

use super::super::*;

fn panel_frame(
    ctx: &egui::Context,
    viewport: egui::Rect,
    time: f64,
    events: Vec<egui::Event>,
    ruler: &mut CutRuler,
) -> SectionPanelOut {
    let raw = egui::RawInput {
        screen_rect: Some(viewport),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut captured = None;
    ctx.run_ui(raw, |ui| {
        let locale = crate::i18n::LocaleManager::for_tests();
        let cam = SliceCam {
            focus: Vec3::ZERO,
            normal: Vec3::Z,
            half_extent: 12.0,
        };
        let render = SectionRender {
            mode: SectionDisplay::Lines,
            measure_mode: SliceMeasureMode::Distance,
            magnet: false,
            texture: None,
            section: None,
            color_for: |_: SceneMeshId| ThemeTokens::from_context(ctx).text(),
        };
        captured = Some(show_section_panel_with_basis(SectionPanelInput {
            ui,
            viewport_rect: viewport,
            cam,
            basis: SliceBasis::from_normal(cam.normal),
            ruler,
            render,
            locale: &locale,
            unit: UnitDisplay::Millimeters,
        }));
    })
    .drop_without_applying_deltas();
    captured.expect("section panel frame runs")
}

fn panel_viewport() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 820.0))
}

fn primary_press(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn stationary_hold_is_not_a_pan() {
    let ctx = egui::Context::default();
    let viewport = panel_viewport();
    let center = section_image_rect_for(viewport)
        .expect("the section panel fits the proof viewport")
        .center();
    let mut ruler = CutRuler::default();
    // Warm up egui's hit testing against the previous frame's widget rect.
    panel_frame(
        &ctx,
        viewport,
        0.0,
        vec![egui::Event::PointerMoved(center)],
        &mut ruler,
    );
    let pressed = panel_frame(
        &ctx,
        viewport,
        0.1,
        vec![egui::Event::PointerMoved(center), primary_press(center)],
        &mut ruler,
    );
    assert!(!pressed.panned, "the press frame does not pan");

    // egui's default max_click_duration is 0.8 s. A click-and-drag widget held
    // still longer than that is reported as dragged even with zero motion.
    let held = panel_frame(&ctx, viewport, 1.0, Vec::new(), &mut ruler);
    assert_eq!(held.pan_delta, Vec3::ZERO, "a still pointer moves nothing");
    assert!(
        !held.panned,
        "SectionPanelOut::panned says whether the panel panned this frame; \
         a stationary hold with a zero delta did not pan"
    );
}

#[test]
fn drag_keeps_the_grabbed_point_under_the_pointer() {
    let ctx = egui::Context::default();
    let viewport = panel_viewport();
    let image =
        section_image_rect_for(viewport).expect("the section panel fits the proof viewport");
    let press = image.center();
    let mut ruler = CutRuler::default();
    panel_frame(
        &ctx,
        viewport,
        0.0,
        vec![egui::Event::PointerMoved(press)],
        &mut ruler,
    );
    panel_frame(
        &ctx,
        viewport,
        0.1,
        vec![egui::Event::PointerMoved(press), primary_press(press)],
        &mut ruler,
    );

    // Move 2 points first (inside egui's 6-point click threshold), then 8 more.
    let first = press + egui::vec2(2.0, 0.0);
    let second = press + egui::vec2(10.0, 0.0);
    let partial = panel_frame(
        &ctx,
        viewport,
        0.2,
        vec![egui::Event::PointerMoved(first)],
        &mut ruler,
    );
    assert!(
        !partial.panned,
        "below the drag threshold it is still a press"
    );
    let dragged = panel_frame(
        &ctx,
        viewport,
        0.3,
        vec![egui::Event::PointerMoved(second)],
        &mut ruler,
    );
    assert!(dragged.panned, "past the drag threshold the panel pans");

    let cam = SliceCam {
        focus: Vec3::ZERO,
        normal: Vec3::Z,
        half_extent: 12.0,
    };
    let basis = SliceBasis::from_normal(cam.normal);
    let map = SlicePlaneMap::new_with_basis(cam, image, basis);
    let moved_cam = SliceCam {
        focus: cam.focus + dragged.pan_delta,
        ..cam
    };
    let moved = SlicePlaneMap::new_with_basis(moved_cam, image, basis);
    let grabbed = map.panel_to_world(press);
    let back = moved.world_to_panel(grabbed);
    assert!(
        (back - second).length() < 0.1,
        "the grabbed world point must follow the pointer across the whole drag: \
         {back:?} instead of {second:?}"
    );
}
