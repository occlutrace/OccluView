use super::*;
use crate::ui::theme::{self, ButtonKind, ThemeTokens};

#[test]
fn cell_width_splits_a_row_into_equal_columns() {
    let width = cell_width(212.0, 4, 6.0);
    assert!((width - 48.5).abs() < 0.01, "unexpected cell width {width}");
    assert!((4.0 * width + 3.0 * 6.0 - 212.0).abs() < 0.01);
    assert!(
        cell_width(212.0, 3, 6.0) > cell_width(212.0, 4, 6.0),
        "fewer controls in the same row means wider cells"
    );
    assert!(
        cell_width(212.0, 4, 6.0) > cell_width(212.0, 4, 12.0),
        "a wider gap leaves less for each cell"
    );
    assert!(
        cell_width(300.0, 4, 6.0) > cell_width(212.0, 4, 6.0),
        "a wider row means wider cells"
    );
}

#[test]
fn cell_width_never_collapses_below_a_legible_minimum() {
    assert!(cell_width(10.0, 4, 6.0) >= 24.0);
}

#[test]
fn a_focused_primary_editor_button_shows_a_ring() {
    let ctx = egui::Context::default();
    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            focused: true,
            events: vec![tab],
            ..Default::default()
        },
        |ui| {
            theme::window_button(ui, None, "Done", ButtonKind::Primary, true);
        },
    );
    output.textures_delta.clear();

    let ink = ThemeTokens::from_context(&ctx).on_accent();
    assert!(
        output.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Rect(rect)
                if rect.stroke.color == ink
                    && (rect.stroke.width - metrics::FOCUS_STROKE_PX).abs() <= 0.01
        )),
        "no ring on the accent fill"
    );
}
