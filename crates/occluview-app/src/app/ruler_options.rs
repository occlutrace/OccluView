//! The Ruler options strip: how a ruler ending on another ruler's line meets it.
//! Reflects `ruler_line_angle`; Shift held picks the other choice.

use eframe::egui;

use crate::i18n::message_id;
use crate::measure::overlay::ruler_line_angle_key;
use crate::measure::tool::MeasureMode;
use crate::settings::RulerLineAngle;
use crate::ui::chip::{ChipState, chip};
use crate::ui::icons::AppIcon;
use crate::ui::theme;

use super::SceneContext;

const STRIP_ID: &str = "ruler-options-strip";

/// Gap between the ruler options strip and viewport chrome in points.
const STRIP_GAP_PX: f32 = 10.0;

/// Initial width of the ruler options strip in points.
const STRIP_FIRST_WIDTH_PX: f32 = 420.0;

/// Horizontal chip padding used by the ruler options strip in points.
const CHIP_PADDING_PX: f32 = 22.0;

/// Width the glyph adds in a chip, as `ui::chip::chip` draws it.
const CHIP_GLYPH_PX: f32 = 20.0;

/// Font size of ruler option labels and notes in points.
const STRIP_LABEL_FONT_SIZE: f32 = 11.5;
/// Height of the divider in the ruler options strip in points.
const STRIP_DIVIDER_HEIGHT: f32 = 18.0;
/// Font size of the Shift keycap in points.
const KEYCAP_FONT_SIZE: f32 = 10.5;
/// Horizontal padding of the Shift keycap in points.
const KEYCAP_PADDING_X: f32 = 10.0;
/// Corner radius of the Shift keycap in points.
const KEYCAP_RADIUS: f32 = 3.0;
/// Fill opacity of the held Shift keycap.
const KEYCAP_HELD_FILL_OPACITY: f32 = 0.16;
/// Border opacity of the Shift keycap.
const KEYCAP_BORDER_OPACITY: f32 = 0.6;

impl SceneContext<'_> {
    /// The live choice: the setting, or its opposite while Shift is held.
    pub(super) fn ruler_line_angle(&self, ctx: &egui::Context) -> RulerLineAngle {
        let chosen = self.persistence.settings.ruler_line_angle;
        if ctx.input(|input| input.modifiers.shift) {
            chosen.other()
        } else {
            chosen
        }
    }

    /// Paint the strip while the Ruler is armed and apply a click on it.
    /// It is its own foreground layer, so clicks on it do not reach the viewport.
    pub(super) fn show_ruler_options(&mut self, ctx: &egui::Context, viewport_rect: egui::Rect) {
        if self.tools.measure.mode() != Some(MeasureMode::Ruler) {
            return;
        }
        let live = self.ruler_line_angle(ctx);
        let id = egui::Id::new((STRIP_ID, self.scene_key));
        let width = ctx
            .memory(|memory| memory.area_rect(id))
            .map_or(STRIP_FIRST_WIDTH_PX, |rect| rect.width());
        let origin = self.ruler_options_origin(ctx, viewport_rect, width);
        let locale = &self.ui.locale;
        let title = locale.tr(message_id!("measure-line-angle"));
        let hint = locale.tr(message_id!("measure-line-angle-hint"));
        let shift_note = locale.tr(message_id!("measure-line-angle-shift"));
        let mut chosen = None;
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(origin)
            .constrain_to(viewport_rect)
            .show(ctx, |ui| {
                theme::overlay_frame(theme::ThemeTokens::from_ui(ui)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::metrics::SPACE_S;
                        ui.label(
                            egui::RichText::new(&title)
                                .size(theme::metrics::FONT_LABEL_PX)
                                .color(theme::ThemeTokens::from_context(ctx).text_muted()),
                        )
                        .on_hover_text(&hint);
                        for option in RulerLineAngle::OPTIONS {
                            let label = locale.tr(ruler_line_angle_key(option));
                            let icon = match option {
                                RulerLineAngle::Free => AppIcon::AngleFree,
                                RulerLineAngle::Perpendicular => AppIcon::AngleRight,
                            };
                            let text_width = ui
                                .painter()
                                .layout_no_wrap(
                                    label.clone(),
                                    egui::FontId::proportional(STRIP_LABEL_FONT_SIZE),
                                    theme::ThemeTokens::from_context(ctx).text(),
                                )
                                .rect
                                .width();
                            let response = chip(
                                ui,
                                text_width + CHIP_GLYPH_PX + CHIP_PADDING_PX,
                                Some(icon),
                                &label,
                                ChipState::new(true, live == option),
                            )
                            .on_hover_text(&hint);
                            if response.clicked() {
                                chosen = Some(option);
                            }
                        }
                        theme::vertical_divider(ui, STRIP_DIVIDER_HEIGHT);
                        shift_keycap(ui, live != self.persistence.settings.ruler_line_angle);
                        ui.label(
                            egui::RichText::new(&shift_note)
                                .size(STRIP_LABEL_FONT_SIZE)
                                .color(theme::ThemeTokens::from_context(ctx).text_weak()),
                        );
                    });
                });
            });
        if let Some(option) = chosen {
            if self.persistence.settings.ruler_line_angle != option {
                self.persistence.settings.ruler_line_angle = option;
                self.persistence.settings_persistence.mark_dirty();
            }
            ctx.request_repaint();
        }
    }

    /// Top-left corner for a strip `width` wide above the viewport.
    fn ruler_options_origin(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        width: f32,
    ) -> egui::Pos2 {
        let layers = self.layers_panel_rect(ctx, viewport_rect);
        let layers_right = layers
            .intersects(viewport_rect)
            .then_some(layers.right() + STRIP_GAP_PX);
        let top = if self.tools.contacts.is_open() {
            self.scene_contact_bar_rect(ctx, viewport_rect).bottom() + STRIP_GAP_PX
        } else if layers.intersects(viewport_rect) && viewport_rect.right() - layers.right() < width
        {
            layers.bottom() + STRIP_GAP_PX
        } else {
            viewport_rect.top() + STRIP_GAP_PX
        };
        strip_origin(viewport_rect, width, layers_right, top)
    }
}

/// Center a strip over `viewport_rect`, right of `clear_of`, kept inside.
fn strip_origin(
    viewport_rect: egui::Rect,
    width: f32,
    clear_of: Option<f32>,
    top: f32,
) -> egui::Pos2 {
    let centred = viewport_rect.center().x - width * 0.5;
    let left = clear_of.map_or(centred, |clear| centred.max(clear));
    let left = left
        .min(viewport_rect.right() - STRIP_GAP_PX - width)
        .max(viewport_rect.left() + STRIP_GAP_PX);
    egui::pos2(left, top)
}

fn shift_keycap(ui: &mut egui::Ui, held: bool) {
    let font = egui::FontId::proportional(KEYCAP_FONT_SIZE);
    let ink = if held {
        theme::ThemeTokens::from_ui(ui).accent()
    } else {
        theme::ThemeTokens::from_ui(ui).text_muted()
    };
    let galley = ui.painter().layout_no_wrap("Shift".to_owned(), font, ink);
    let size = galley.size() + egui::vec2(KEYCAP_PADDING_X, theme::metrics::SPACE_XS);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    if held {
        painter.rect_filled(
            rect,
            KEYCAP_RADIUS,
            theme::ThemeTokens::from_ui(ui)
                .accent()
                .gamma_multiply(KEYCAP_HELD_FILL_OPACITY),
        );
    }
    painter.rect_stroke(
        rect,
        KEYCAP_RADIUS,
        egui::Stroke::new(1.0_f32, ink.gamma_multiply(KEYCAP_BORDER_OPACITY)),
        egui::StrokeKind::Middle,
    );
    painter.galley(rect.center() - galley.size() * 0.5, galley, ink);
}

#[cfg(test)]
mod tests;
