//! The Ruler options strip: how a ruler ending on another ruler's line meets it.
//! Reflects `ruler_line_angle`; Shift held picks the other choice.

use eframe::egui;

use crate::i18n::message_id;
use crate::measure::overlay::ruler_line_angle_key;
use crate::measure::tool::MeasureMode;
use crate::settings::RulerLineAngle;
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, Segment, ThemeTokens, TitleBar, metrics};

use super::SceneContext;

/// Room the title row keeps for the close target, in points.
const TITLE_CLOSE_ROOM_PX: f32 = 25.0;
const STRIP_ID: &str = "ruler-options-strip";

/// Gap between the ruler options strip and viewport chrome in points.
const STRIP_GAP_PX: f32 = 10.0;

/// Minimum width of the ruler options strip in points.
const STRIP_MIN_WIDTH_PX: f32 = 180.0;

/// Body padding of the ruler options strip, in points.
const STRIP_PADDING_PX: i8 = 10;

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
        let locale = &self.ui.locale;
        let title = locale.tr(message_id!("measure-line-angle"));
        let hint = locale.tr(message_id!("measure-line-angle-hint"));
        let shift_note = locale.tr(message_id!("measure-line-angle-shift"));
        let close_label = locale.tr(message_id!("help-close"));
        let tooltip = format!("{hint}\n{shift_note}");
        let labels: Vec<String> = RulerLineAngle::OPTIONS
            .iter()
            .map(|option| locale.tr(ruler_line_angle_key(*option)))
            .collect();
        let width = ruler_strip_width(ctx, &title, &labels, viewport_rect.width());
        let origin = self.ruler_options_origin(ctx, viewport_rect, width);
        let mut chosen = None;
        let mut closed = false;
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(origin)
            .constrain_to(viewport_rect)
            .show(ctx, |ui| {
                let tokens = ThemeTokens::from_ui(ui);
                theme::window_frame(tokens).show(ui, |ui| {
                    ui.set_width(width);
                    let bar = TitleBar {
                        title: &title,
                        icon: None,
                        close_label: &close_label,
                        close_enabled: true,
                        drag: None,
                        tooltip: Some(&tooltip),
                    };
                    closed = theme::title_bar(ui, bar);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::same(STRIP_PADDING_PX))
                        .show(ui, |ui| {
                            theme::style_window_body(ui, tokens);
                            let segments: Vec<Segment<'_>> = RulerLineAngle::OPTIONS
                                .iter()
                                .enumerate()
                                .map(|(index, option)| Segment {
                                    icon: Some(match option {
                                        RulerLineAngle::Free => AppIcon::AngleFree,
                                        RulerLineAngle::Perpendicular => AppIcon::AngleRight,
                                    }),
                                    label: &labels[index],
                                    tooltip: Some(&hint),
                                    enabled: true,
                                    active: live == *option,
                                })
                                .collect();
                            if let Some(index) = theme::segmented(ui, &segments) {
                                chosen = RulerLineAngle::OPTIONS.get(index).copied();
                            }
                        });
                });
            });
        if closed {
            self.tools.measure.disarm();
            ctx.request_repaint();
            return;
        }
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
        } else if layers.intersects(viewport_rect)
            && viewport_rect.right() - layers.right() < width + STRIP_GAP_PX * 2.0
        {
            layers.bottom() + STRIP_GAP_PX
        } else {
            viewport_rect.top() + STRIP_GAP_PX
        };
        strip_origin(viewport_rect, width, layers_right, top)
    }
}

fn ruler_strip_width(
    ctx: &egui::Context,
    title: &str,
    labels: &[String],
    viewport_width: f32,
) -> f32 {
    let title_width = ctx.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                title.to_owned(),
                egui::FontId::proportional(metrics::WINDOW_TEXT_PX),
                egui::Color32::WHITE,
            )
            .size()
            .x
    });
    let label_width = labels
        .iter()
        .map(|label| {
            ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(
                        label.clone(),
                        egui::FontId::proportional(metrics::WINDOW_TEXT_PX),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            })
        })
        .fold(0.0_f32, f32::max);
    let cell = label_width
        + metrics::WINDOW_ICON_PX
        + metrics::WINDOW_ICON_GAP_PX
        + metrics::SEGMENT_PAD_X_PX * 2.0;
    #[expect(
        clippy::cast_precision_loss,
        reason = "The ruler strip has two options, exactly representable in f32."
    )]
    let seg_width = cell * labels.len() as f32
        + metrics::WINDOW_ROW_GAP_PX * (labels.len().saturating_sub(1) as f32);
    let title_need =
        metrics::WINDOW_PADDING_PX + title_width + metrics::SPACE_XS + TITLE_CLOSE_ROOM_PX;
    (seg_width.max(title_need) + metrics::WINDOW_PADDING_PX * 2.0)
        .max(STRIP_MIN_WIDTH_PX)
        .min((viewport_width - STRIP_GAP_PX * 2.0).max(STRIP_MIN_WIDTH_PX))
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

#[cfg(test)]
mod tests;
