//! The two chips that show which scan moves onto which.

use eframe::egui;

use crate::align::markings::AlignSide;
use crate::ui::text_fit::shorten_tail;
use crate::ui::theme::{self, metrics};

/// Display names of the moving and fixed scans and how they were chosen.
#[derive(Clone)]
pub struct AlignRoles {
    /// Display name of the moving scan.
    pub moving: String,
    /// Display name of the fixed scan.
    pub fixed: String,
    /// Whether the roles were inferred rather than chosen.
    pub implied: bool,
    /// Layer color of the moving scan.
    pub moving_tint: egui::Color32,
    /// Layer color of the fixed scan.
    pub fixed_tint: egui::Color32,
}

impl AlignRoles {
    fn sentence(&self, locale: &crate::i18n::LocaleManager) -> String {
        let moving = self.moving.trim();
        let fixed = self.fixed.trim();
        let key = if self.implied {
            crate::i18n::message_id!("align-pair-guessed")
        } else {
            crate::i18n::message_id!("align-pair-decided")
        };
        locale.tr_with(key, &[("moving", moving), ("fixed", fixed)])
    }

    fn hint(&self, locale: &crate::i18n::LocaleManager) -> String {
        let key = if self.implied {
            crate::i18n::message_id!("align-pair-hint-guessed")
        } else {
            crate::i18n::message_id!("align-pair-hint-decided")
        };
        locale.tr_with(
            key,
            &[("moving", self.moving.trim()), ("fixed", self.fixed.trim())],
        )
    }

    /// Display name of the scan on `side`.
    pub fn side_name(&self, side: AlignSide) -> String {
        match side {
            AlignSide::Moving => shorten_tail(&self.moving),
            AlignSide::Fixed => shorten_tail(&self.fixed),
        }
    }
}

/// Width of the arrow between the two chips, in points.
const ARROW_WIDTH_PX: f32 = 26.0;
/// Half length of the arrow shaft, in points.
const ARROW_HALF_PX: f32 = 8.0;
/// Reach of an arrow head, in points.
const ARROW_HEAD_PX: f32 = 3.5;
/// Edge of the layer color square on a chip, in points.
const SWATCH_PX: f32 = 10.0;
/// Height of a role chip, in points.
const CHIP_HEIGHT_PX: f32 = 30.0;

/// The longest middle-elided form of `name` that fits `width` points.
fn fit_name(painter: &egui::Painter, name: &str, font: &egui::FontId, width: f32) -> String {
    let fits = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
            <= width
    };
    let chars: Vec<char> = name.trim().chars().collect();
    if fits(name.trim()) {
        return name.trim().to_owned();
    }
    // The end of a scan name usually tells two files apart, so it keeps the larger share.
    for kept in (2..chars.len()).rev() {
        let head = kept / 3;
        let text: String = chars[..head]
            .iter()
            .chain(std::iter::once(&'…'))
            .chain(&chars[chars.len() - (kept - head)..])
            .collect();
        if fits(&text) {
            return text;
        }
    }
    "…".to_owned()
}

fn paint_chip(
    painter: &egui::Painter,
    rect: egui::Rect,
    name: &str,
    tint: egui::Color32,
    fixed: bool,
    ink: egui::Color32,
    tokens: theme::ThemeTokens,
) {
    if fixed {
        painter.rect_filled(rect, metrics::RADIUS_CONTROL_PX, tokens.row_hover_fill());
    }
    painter.rect_stroke(
        rect,
        metrics::RADIUS_CONTROL_PX,
        egui::Stroke::new(1.0_f32, tokens.panel_stroke()),
        egui::StrokeKind::Inside,
    );
    let swatch = egui::Rect::from_center_size(
        egui::pos2(
            rect.left() + metrics::SPACE_M + SWATCH_PX * 0.5,
            rect.center().y,
        ),
        egui::Vec2::splat(SWATCH_PX),
    );
    painter.rect(
        swatch,
        metrics::RADIUS_SMALL_PX,
        tint,
        egui::Stroke::new(1.0_f32, tokens.panel_stroke()),
        egui::StrokeKind::Inside,
    );
    let left = swatch.right() + metrics::SPACE_S;
    let font = egui::FontId::proportional(metrics::WINDOW_SECONDARY_PX);
    let text = fit_name(
        painter,
        name,
        &font,
        rect.right() - metrics::SPACE_XS - left,
    );
    painter.text(
        egui::pos2(left, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        font,
        ink,
    );
}

/// The arrow from the moving chip to the fixed one; both heads while hovered,
/// which says a click turns the pair around.
fn paint_arrow(painter: &egui::Painter, center: egui::Pos2, ink: egui::Color32, both: bool) {
    let stroke = egui::Stroke::new(1.5_f32, ink);
    let left = center - egui::vec2(ARROW_HALF_PX, 0.0);
    let right = center + egui::vec2(ARROW_HALF_PX, 0.0);
    painter.line_segment([left, right], stroke);
    let head = |tip: egui::Pos2, back: f32| {
        for side in [-ARROW_HEAD_PX, ARROW_HEAD_PX] {
            painter.line_segment([tip, tip + egui::vec2(back, side)], stroke);
        }
    };
    head(right, -ARROW_HEAD_PX);
    if both {
        head(left, ARROW_HEAD_PX);
    }
}

/// Show the two scans as chips, moving first; a click on the row swaps them.
pub(super) fn show(
    ui: &mut egui::Ui,
    roles: Option<&AlignRoles>,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> bool {
    let Some(roles) = roles else {
        return false;
    };
    let tokens = theme::ThemeTokens::from_ui(ui);
    let width = ui.available_width().max(1.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, CHIP_HEIGHT_PX), sense);
    let chip_width = ((width - ARROW_WIDTH_PX) * 0.5).max(1.0);
    let size = egui::vec2(chip_width, CHIP_HEIGHT_PX);
    let moving = egui::Rect::from_min_size(rect.min, size);
    let fixed = egui::Rect::from_min_size(egui::pos2(rect.right() - chip_width, rect.top()), size);
    let hovered = enabled && (response.hovered() || response.has_focus());
    // A guessed pair stays faint until the first click decides it.
    let ink = if roles.implied {
        tokens.text_weak()
    } else {
        tokens.text()
    };
    let painter = ui.painter();
    paint_chip(
        painter,
        moving,
        &roles.moving,
        roles.moving_tint,
        false,
        ink,
        tokens,
    );
    paint_chip(
        painter,
        fixed,
        &roles.fixed,
        roles.fixed_tint,
        true,
        ink,
        tokens,
    );
    let arrow_ink = if hovered {
        tokens.text()
    } else {
        tokens.text_weak()
    };
    paint_arrow(painter, rect.center(), arrow_ink, hovered);
    theme::paint_focus_ring(
        painter,
        &response,
        rect,
        metrics::RADIUS_CONTROL_PX,
        tokens.accent(),
    );
    let label = locale.tr(crate::i18n::message_id!("align-pair-swap"));
    crate::ui::accessibility::button(&response, &label, enabled, None);
    let tooltip = format!(
        "{}\n{}\n{}",
        roles.sentence(locale),
        roles.hint(locale),
        locale.tr(crate::i18n::message_id!("align-pair-swap-hint")),
    );
    response.on_hover_text(tooltip).clicked() && enabled
}

#[cfg(test)]
mod tests;
