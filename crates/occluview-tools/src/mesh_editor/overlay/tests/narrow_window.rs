//! Mesh editor window layout at its minimum width.

use crate::i18n::message_id;
use crate::ui::theme::metrics;

use super::*;

/// The smallest window the overlay allows is `MESH_EDITOR_WINDOW_MIN_WIDTH_PX`
/// wide; `overlay::show` sets its body to that width minus `MESH_EDITOR_BODY_INSET_PX`.
/// Undo/Redo use 42 px each, Cancel/Done use at least 48 px each, and three 6 px
/// gaps separate the four buttons, so the row needs 198 px and must stay inside
/// the 176 px body.
#[test]
fn commit_bar_fits_the_minimum_window_width() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let content_width =
        metrics::MESH_EDITOR_WINDOW_MIN_WIDTH_PX - metrics::MESH_EDITOR_BODY_INSET_PX;
    let state = MeshEditorPanelState::default();
    let locale = LocaleManager::for_tests();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(content_width, 400.0),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.spacing_mut().item_spacing =
                        egui::vec2(metrics::SPACE_S, metrics::SPACE_2XS);
                    let _ = commit_bar(ui, &state, true, &locale);
                },
            );
        },
    );
    output.textures_delta.clear();
    for label in ["Undo", "Redo", "Cancel", "Done"] {
        let bounds = control_bounds(&output, label, egui::accesskit::Role::Button);
        assert!(
            bounds.right() <= content_width + 0.01,
            "{label} ends at {:.2} px, past the {content_width} px body",
            bounds.right()
        );
    }
}

fn content_width() -> f32 {
    metrics::MESH_EDITOR_WINDOW_MIN_WIDTH_PX - metrics::MESH_EDITOR_BODY_INSET_PX
}

fn scope_output(
    ctx: &egui::Context,
    width: f32,
    events: Vec<egui::Event>,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> egui::FullOutput {
    let mut add_contents = Some(add_contents);
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 400.0),
            )),
            focused: true,
            events,
            ..Default::default()
        },
        |ui| {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 400.0),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.spacing_mut().item_spacing =
                        egui::vec2(metrics::SPACE_S, metrics::SPACE_2XS);
                    if let Some(add_contents) = add_contents.take() {
                        add_contents(ui);
                    }
                },
            );
        },
    );
    output.textures_delta.clear();
    output
}

fn painted_text_rect(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Rect> {
    fn walk(shape: &egui::epaint::Shape, needle: &str) -> Option<egui::Rect> {
        match shape {
            egui::epaint::Shape::Text(text) if text.galley.text() == needle => {
                Some(text.visual_bounding_rect())
            }
            egui::epaint::Shape::Vec(shapes) => shapes.iter().find_map(|shape| walk(shape, needle)),
            _ => None,
        }
    }
    shapes.iter().find_map(|shape| walk(&shape.shape, needle))
}

/// A 176 px body splits the two tabs to 72 px each. Russian
/// "Редактирование сетки" and other long translations are wider than that, and
/// `tab_pill` paints the text centered without clipping, so it overlaps neighbors.
#[test]
fn tab_labels_fit_at_the_minimum_window_width() {
    let state = MeshEditorPanelState::default();
    let width = content_width();
    for tag in ["ru", "fr", "de", "es", "it", "pt-BR"] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let locale = LocaleManager::for_tests_in(&[tag]);
        for _ in 0..2 {
            scope_output(&ctx, width, Vec::new(), |ui| {
                let _ = tab_strip(ui, &state, &locale);
            })
            .drop_without_applying_deltas();
        }
        let output = scope_output(&ctx, width, Vec::new(), |ui| {
            let _ = tab_strip(ui, &state, &locale);
        });
        for key in [
            message_id!("meshedit-tab-edit"),
            message_id!("meshedit-tab-sculpt"),
        ] {
            let label = locale.tr(key);
            let bounds = control_bounds(&output, &label, egui::accesskit::Role::Button);
            let painted = painted_text_rect(&output.shapes, &label)
                .unwrap_or_else(|| panic!("{tag}: tab label {label:?} is not painted"));
            let min = painted.min.x;
            let max = painted.max.x;
            let left = bounds.min.x;
            let right = bounds.max.x;
            assert!(
                min >= left - 0.01 && max <= right + 0.01,
                "{tag}: tab label {label:?} spans {min:.1}..{max:.1} px, \
                 outside its {left:.1}..{right:.1} px pill"
            );
        }
    }
}

/// The close-holes row gives the tool cell 92 px and the remaining 78 px to the
/// limit control. Its checkbox (18 px), label, 6 px gaps and `DragValue` (at least
/// 40 px) need more than 78 px, so the numeric field leaves the 176 px body.
#[test]
fn close_holes_limit_fits_the_minimum_window_width() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let locale = LocaleManager::for_tests();
    let state = MeshEditorPanelState::default();
    let width = content_width();
    for _ in 0..2 {
        scope_output(&ctx, width, Vec::new(), |ui| {
            let _ = close_holes(ui, SceneKey::INITIAL, &state, true, &locale);
        })
        .drop_without_applying_deltas();
    }
    let output = scope_output(&ctx, width, Vec::new(), |ui| {
        let _ = close_holes(ui, SceneKey::INITIAL, &state, true, &locale);
    });
    for (label, role) in [
        ("limit", egui::accesskit::Role::CheckBox),
        ("Maximum perimeter", egui::accesskit::Role::SpinButton),
    ] {
        let bounds = control_bounds(&output, label, role);
        assert!(
            bounds.right() <= width + 0.01,
            "{label} ends at {:.1} px, past the {width} px body",
            bounds.right()
        );
    }
}
