// The tests use a fake monospace measure (chars × px) and compare extensions.
#![allow(
    clippy::cast_precision_loss,
    clippy::case_sensitive_file_extension_comparisons,
    reason = "test lengths are small and extensions are intentionally compared as text"
)]

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme::{ThemeTokens, metrics};

use super::{MENU_HOVER_FILL_OPACITY, elide_middle, menu_item_state, menu_title_name};

#[test]
fn menu_title_name_strips_a_path_to_its_file_name() {
    assert_eq!(
        menu_title_name(r"C:\cases\lower_scan.stl"),
        "lower_scan.stl"
    );
    assert_eq!(menu_title_name("/home/clinic/upper.ply"), "upper.ply");
    assert_eq!(menu_title_name("Upper arch"), "Upper arch");
    assert_eq!(menu_title_name("weird/"), "weird/");
}

#[test]
fn elide_middle_leaves_a_short_name_untouched() {
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    assert_eq!(elide_middle("lower.stl", 400.0, measure), "lower.stl");
}

#[test]
fn elide_middle_returns_a_two_character_name_unchanged_when_it_overflows() {
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    assert_eq!(elide_middle("ab", 3.0, measure), "ab");
}

#[test]
fn elide_middle_keeps_prefix_and_extension_for_a_long_name() {
    let name = "synthetic-arch-2026-06-30-final-waxupmodel.stl";
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    let max = 22.0 * 7.0;

    let out = elide_middle(name, max, measure);

    assert!(
        out.contains('…'),
        "a long name should be middle-elided: {out}"
    );
    assert!(
        out.ends_with(".stl"),
        "the file extension must stay visible: {out}"
    );
    let head: String = out.chars().take_while(|&c| c != '…').collect();
    assert!(
        name.starts_with(&head),
        "the elided head must be a real prefix of the name: {out}"
    );
    assert!(
        measure(&out) <= max,
        "the elided title must fit the width budget: {out}"
    );
    assert!(
        out.chars().count() < name.chars().count(),
        "the elided title must be shorter than the original: {out}"
    );
}

#[test]
fn elide_middle_falls_back_to_the_ellipsis_when_nothing_fits() {
    let measure = |s: &str| s.chars().count() as f32 * 7.0;
    assert_eq!(elide_middle("anything.stl", 3.0, measure), "…");
}

#[test]
fn focused_enabled_menu_row_gets_the_hover_highlight_and_a_focus_ring() {
    let ctx = egui::Context::default();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(240.0, 60.0),
        )),
        focused: true,
        ..Default::default()
    };
    ctx.run_ui(input(), |ui| {
        let response = menu_item_state(ui, AppIcon::FlipNormals, "Flip normals", true, None);
        response.request_focus();
    })
    .drop_without_applying_deltas();
    let mut output = ctx.run_ui(input(), |ui| {
        menu_item_state(ui, AppIcon::FlipNormals, "Flip normals", true, None);
    });
    output.textures_delta.clear();

    let accent = ThemeTokens::from_context(&ctx).accent();
    let highlight = accent.gamma_multiply(MENU_HOVER_FILL_OPACITY);
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => rect.fill == highlight,
            _ => false,
        }),
        "a focused enabled row must paint the hover fill"
    );
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent
                    && (rect.stroke.width - metrics::FOCUS_STROKE_PX).abs() <= 0.01
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        }),
        "a focused enabled row must paint an accent focus ring inside its rect"
    );
}
