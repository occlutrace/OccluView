//! Custom-painted rows for the Layers context menu.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, metrics};

/// Opacity of the hovered context-menu row fill.
const MENU_HOVER_FILL_OPACITY: f32 = 0.12;

/// One custom-painted context-menu row: a vector glyph in a fixed gutter, then the label.
pub(super) fn menu_item(
    ui: &mut egui::Ui,
    icon: AppIcon,
    label: &str,
    enabled: bool,
) -> egui::Response {
    menu_item_state(ui, icon, label, enabled, None)
}

pub(super) fn menu_item_state(
    ui: &mut egui::Ui,
    icon: AppIcon,
    label: &str,
    enabled: bool,
    selected: Option<bool>,
) -> egui::Response {
    let tokens = theme::ThemeTokens::from_ui(ui);
    let width = ui.available_width();
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, metrics::MENU_ROW_HEIGHT_PX), sense);

    let hovered = enabled && response.hovered();
    let fg = if !enabled {
        ui.visuals().weak_text_color()
    } else if hovered {
        tokens.accent()
    } else {
        tokens.text()
    };

    let painter = ui.painter();
    if hovered {
        painter.rect_filled(
            rect,
            metrics::RADIUS_CELL_PX,
            tokens.accent().gamma_multiply(MENU_HOVER_FILL_OPACITY),
        );
    }
    let icon_center = egui::pos2(
        rect.left() + metrics::MENU_PAD_LEFT_PX + metrics::MENU_GUTTER_PX * 0.5,
        rect.center().y,
    );
    let icon_rect =
        egui::Rect::from_center_size(icon_center, egui::Vec2::splat(metrics::MENU_ICON_PX));
    crate::ui::icons::paint(painter, icon_rect, icon, fg);
    painter.text(
        egui::pos2(
            rect.left()
                + metrics::MENU_PAD_LEFT_PX
                + metrics::MENU_GUTTER_PX
                + metrics::MENU_LABEL_GAP_PX,
            rect.center().y,
        ),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(metrics::FONT_TOOLBAR_PX),
        fg,
    );
    crate::ui::accessibility::button(&response, label, enabled, selected);
    response
}

/// Menu title: the layer label reduced to its final path component, then
/// middle-elided to keep its extension visible.
pub(super) fn menu_title(ui: &mut egui::Ui, label: &str) {
    let name = menu_title_name(label);
    let font = egui::FontId::proportional(metrics::FONT_CAPTION_PX);
    let budget = ui.available_width();
    // A cloned context lets the measure closure avoid borrowing `ui`.
    let ctx = ui.ctx().clone();
    let measure = {
        let font = font.clone();
        move |text: &str| {
            ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            })
        }
    };
    let title = elide_middle(name, budget, measure);
    ui.label(
        egui::RichText::new(title)
            .weak()
            .size(metrics::FONT_CAPTION_PX),
    );
}

/// Final component of `label`; `label` unchanged when it ends in a separator.
fn menu_title_name(label: &str) -> &str {
    label
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(label)
}

/// Middle-elide `text` to fit `max_width` px, keeping a prefix and a suffix joined
/// by '…'. The tail gets the extra character, so an extension stays visible; an
/// input of at most two characters is returned unchanged and '…' is the fallback.
fn elide_middle(text: &str, max_width: f32, measure: impl Fn(&str) -> f32) -> String {
    const ELLIPSIS: char = '…';
    if measure(text) <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n <= 2 {
        return text.to_string();
    }
    let build = |keep: usize| -> String {
        let front = keep / 2;
        let back = keep - front;
        let head: String = chars[..front].iter().collect();
        let tail: String = chars[n - back..].iter().collect();
        format!("{head}{ELLIPSIS}{tail}")
    };
    // Assumes the measure is monotone in keep; the search stops at the widest fit.
    let mut lo = 0usize;
    let mut hi = n - 1;
    let mut best = 0usize;
    while lo <= hi {
        let mid = lo.midpoint(hi);
        if measure(&build(mid)) <= max_width {
            best = mid;
            lo = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            hi = mid - 1;
        }
    }
    build(best)
}

#[cfg(test)]
mod tests {
    // The tests use a fake monospace measure (chars × px) and compare extensions.
    #![allow(
        clippy::cast_precision_loss,
        clippy::case_sensitive_file_extension_comparisons,
        reason = "test lengths are small and extensions are intentionally compared as text"
    )]

    use super::{elide_middle, menu_title_name};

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
}
