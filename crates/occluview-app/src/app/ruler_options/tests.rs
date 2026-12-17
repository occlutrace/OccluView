use super::*;
use crate::app::test_support::test_app;

/// Width of the test viewport in points.
const VIEWPORT_WIDTH: f32 = 1200.0;
/// Height of the test viewport in points.
const VIEWPORT_HEIGHT: f32 = 800.0;
/// Width of the strip used by placement tests in points.
const STRIP_WIDTH: f32 = 400.0;
/// Top coordinate of the strip used by placement tests in points.
const STRIP_TOP: f32 = 50.0;
/// Tolerance for comparing strip coordinates in points.
const ORIGIN_TOLERANCE: f32 = 1.0e-3;
/// Clear-of coordinate in the layers-panel placement test in points.
const LAYERS_PANEL_CLEAR_OF: f32 = 520.0;
/// Width of the narrow viewport in the placement test in points.
const NARROW_VIEWPORT_WIDTH: f32 = 500.0;
/// Height of the narrow viewport in the placement test in points.
const NARROW_VIEWPORT_HEIGHT: f32 = 600.0;
/// Clear-of coordinate in the narrow placement test in points.
const NARROW_CLEAR_OF: f32 = 330.0;

fn viewport() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(0.0, theme::metrics::SPACE_3XL),
        egui::vec2(VIEWPORT_WIDTH, VIEWPORT_HEIGHT),
    )
}

#[test]
fn the_strip_centres_over_the_viewport_when_nothing_is_in_the_way() {
    let origin = strip_origin(viewport(), STRIP_WIDTH, None, STRIP_TOP);
    assert!((origin.x - STRIP_WIDTH).abs() < ORIGIN_TOLERANCE);
    assert!((origin.y - STRIP_TOP).abs() < ORIGIN_TOLERANCE);
}

#[test]
fn the_strip_moves_clear_of_the_layers_panel_and_stays_in_the_viewport() {
    let origin = strip_origin(
        viewport(),
        STRIP_WIDTH,
        Some(LAYERS_PANEL_CLEAR_OF),
        STRIP_TOP,
    );
    assert!((origin.x - LAYERS_PANEL_CLEAR_OF).abs() < ORIGIN_TOLERANCE);
    let narrow = egui::Rect::from_min_size(
        egui::pos2(0.0, theme::metrics::SPACE_3XL),
        egui::vec2(NARROW_VIEWPORT_WIDTH, NARROW_VIEWPORT_HEIGHT),
    );
    let origin = strip_origin(narrow, STRIP_WIDTH, Some(NARROW_CLEAR_OF), STRIP_TOP);
    assert!(
        origin.x + STRIP_WIDTH <= narrow.right(),
        "never past the right edge"
    );
    assert!(origin.x >= narrow.left());
}

#[test]
fn shift_selects_the_other_choice() {
    assert_eq!(RulerLineAngle::Free.other(), RulerLineAngle::Perpendicular);
    assert_eq!(RulerLineAngle::Perpendicular.other(), RulerLineAngle::Free);
    assert_eq!(RulerLineAngle::default(), RulerLineAngle::Free);
}

#[test]
fn shift_returns_the_other_line_angle_and_keeps_the_setting() -> anyhow::Result<()> {
    let mut app = test_app("ruler-shift");
    let scene = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("live scene"))?;
    scene.persistence.settings.ruler_line_angle = RulerLineAngle::Free;
    let ctx = egui::Context::default();
    let mut live = None;
    ctx.run_ui(
        egui::RawInput {
            events: vec![egui::Event::ModifiersChanged(egui::Modifiers::SHIFT)],
            ..Default::default()
        },
        |ui| live = Some(scene.ruler_line_angle(ui.ctx())),
    )
    .drop_without_applying_deltas();
    assert_eq!(live, Some(RulerLineAngle::Perpendicular));
    assert_eq!(
        scene.persistence.settings.ruler_line_angle,
        RulerLineAngle::Free
    );
    Ok(())
}
