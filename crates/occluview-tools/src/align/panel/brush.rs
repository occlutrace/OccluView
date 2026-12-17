//! The Brush tool window for excluding parts from matching, opened from the
//! "Exclude selected parts" checkbox.

use eframe::egui;

use crate::align::brush::{AlignBrush, BrushTarget, MAX_RADIUS_MM, MIN_RADIUS_MM};
use crate::align::markings::{AlignSide, MaskCommand};
use crate::align::panel::roles::AlignRoles;
use crate::ui::chip::{ChipState, chip};
use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Width of the Brush window in points.
const WINDOW_WIDTH: f32 = 236.0;

/// Size of the Brush window header glyph, in points.
const HEADER_GLYPH_PX: f32 = 18.0;

/// Font size of the Brush window title, in points.
const TITLE_FONT_PX: f32 = 13.0;

/// Width of the Brush window close target, in points.
const CLOSE_BUTTON_WIDTH_PX: f32 = 22.0;

/// Height of the Brush window close target, in points.
const CLOSE_BUTTON_HEIGHT_PX: f32 = 20.0;

/// What the operator asked for in the Brush window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushPanelAction {
    /// Apply a whole-mesh exclusion command.
    Mask(MaskCommand),
    /// Close the Brush window.
    Close,
}

/// One frame of Brush window state; the brush is edited in place.
pub struct BrushPanelView<'a> {
    /// Viewport rectangle used to place and constrain the window.
    pub viewport_rect: egui::Rect,
    /// Mutable brush settings edited by the window.
    pub brush: &'a mut AlignBrush,
    /// Role names shown beside the moving and fixed targets, when known.
    pub roles: Option<&'a AlignRoles>,
    /// Whether the controls accept operator input.
    pub enabled: bool,
    /// Locale for the window's labels.
    pub locale: &'a crate::i18n::LocaleManager,
}

fn brush_default_pos(viewport_rect: egui::Rect) -> egui::Pos2 {
    let align_left = crate::align::panel::panel_default_pos(viewport_rect, 0).x;
    egui::pos2(
        align_left - theme::metrics::SPACE_XL - WINDOW_WIDTH,
        viewport_rect.top() + theme::metrics::SPACE_XL,
    )
}

/// Show the Brush window; returns what the operator asked for.
pub fn show(
    ctx: &egui::Context,
    scope: egui::Id,
    view: BrushPanelView<'_>,
) -> Option<BrushPanelAction> {
    let mut action = None;
    theme::window(
        theme::ThemeTokens::from_context(ctx),
        view.locale
            .tr(crate::i18n::message_id!("align-brush-title")),
        WINDOW_WIDTH,
    )
    .id(scope.with("occluview_align_brush_window"))
    .title_bar(false)
    .default_pos(brush_default_pos(view.viewport_rect))
    .constrain_to(view.viewport_rect)
    .show(ctx, |ui| {
        super::prepare_window_body(ui, WINDOW_WIDTH);
        action = header(ui, view.locale);
        let body_action = theme::window_contents(ui, view.viewport_rect.height(), |ui| {
            body(ui, view.brush, view.roles, view.enabled, view.locale)
        });
        action = action.or(body_action);
    });
    action
}

fn header(ui: &mut egui::Ui, locale: &crate::i18n::LocaleManager) -> Option<BrushPanelAction> {
    let mut action = None;
    let tokens = theme::ThemeTokens::from_ui(ui);
    ui.horizontal(|ui| {
        let (glyph, _) = ui.allocate_exact_size(
            egui::vec2(HEADER_GLYPH_PX, HEADER_GLYPH_PX),
            egui::Sense::hover(),
        );
        crate::ui::icons::paint(ui.painter(), glyph, AppIcon::MaskBrush, tokens.accent());
        ui.label(
            egui::RichText::new(locale.tr(crate::i18n::message_id!("align-brush-title")))
                .size(TITLE_FONT_PX)
                .color(tokens.text()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (close_rect, close_response) = ui.allocate_exact_size(
                egui::vec2(CLOSE_BUTTON_WIDTH_PX, CLOSE_BUTTON_HEIGHT_PX),
                egui::Sense::click(),
            );
            crate::ui::icons::paint(
                ui.painter(),
                close_rect,
                AppIcon::Close,
                if close_response.hovered() {
                    tokens.text()
                } else {
                    tokens.text_weak()
                },
            );
            if close_response.has_focus() {
                ui.painter().rect_stroke(
                    close_rect,
                    theme::metrics::RADIUS_CELL_PX,
                    egui::Stroke::new(theme::metrics::FOCUS_STROKE_PX, tokens.accent()),
                    egui::StrokeKind::Inside,
                );
            }
            let close_label = locale.tr(crate::i18n::message_id!("align-brush-close"));
            crate::ui::accessibility::button(&close_response, &close_label, true, None);
            if close_response.on_hover_text(&close_label).clicked() {
                action = Some(BrushPanelAction::Close);
            }
        });
    });
    action
}

fn body(
    ui: &mut egui::Ui,
    brush: &mut AlignBrush,
    roles: Option<&AlignRoles>,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<BrushPanelAction> {
    let mut action = None;
    ui.add_space(2.0);
    if let Some(roles) = roles {
        mesh_selection(ui, brush, roles, enabled, locale);
        ui.add_space(2.0);
    }
    action = action.or(mask_commands(ui, enabled, locale));
    ui.add_space(2.0);
    brush_size(ui, brush, enabled, locale);
    auto_radius(ui, brush, enabled, locale);
    action
}

fn mesh_selection(
    ui: &mut egui::Ui,
    brush: &mut AlignBrush,
    roles: &AlignRoles,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(
                theme::metrics::ICON_STANDARD_PX,
                theme::metrics::ICON_STANDARD_PX,
            ),
            egui::Sense::hover(),
        );
        crate::ui::icons::paint(
            ui.painter(),
            rect,
            AppIcon::MaskBrush,
            theme::ThemeTokens::from_ui(ui).text_weak(),
        );
        ui.label(
            egui::RichText::new(locale.tr(crate::i18n::message_id!("align-brush-mesh-selection")))
                .size(theme::metrics::FONT_SMALL_PX)
                .color(theme::ThemeTokens::from_ui(ui).text_muted()),
        );
    });
    for target in BrushTarget::ALL {
        let label = match target {
            BrushTarget::Both => locale.tr(crate::i18n::message_id!("align-brush-both")),
            BrushTarget::Moving => {
                format!(
                    "{} · {}",
                    locale.tr(crate::i18n::message_id!("align-brush-moving")),
                    roles.side_name(AlignSide::Moving)
                )
            }
            BrushTarget::Fixed => {
                format!(
                    "{} · {}",
                    locale.tr(crate::i18n::message_id!("align-brush-fixed")),
                    roles.side_name(AlignSide::Fixed)
                )
            }
        };
        let response = chip(
            ui,
            ui.available_width(),
            None,
            &label,
            ChipState::new(enabled, brush.target() == target),
        );
        let response = if target == BrushTarget::Both {
            response.on_hover_text(locale.tr(crate::i18n::message_id!("align-brush-both-hint")))
        } else {
            response
        };
        if response.clicked() {
            brush.set_target(target);
        }
    }
}

fn mask_commands(
    ui: &mut egui::Ui,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<BrushPanelAction> {
    let mut action = None;
    for command in MaskCommand::ALL {
        // Exhaustive match so a new command fails to build instead of drawing nothing.
        let icon = match command {
            MaskCommand::FitEverywhere => AppIcon::SelectNone,
            MaskCommand::FitNowhere => AppIcon::SelectAll,
            MaskCommand::InvertMarkings => AppIcon::SelectInvert,
            MaskCommand::MarkAutomatic => AppIcon::AlignFit,
        };
        if chip(
            ui,
            ui.available_width(),
            Some(icon),
            &locale.tr(command.label_key()),
            ChipState::new(enabled, false),
        )
        .on_hover_text(locale.tr(command.hint_key()))
        .clicked()
        {
            action = Some(BrushPanelAction::Mask(command));
        }
    }
    action
}

fn brush_size(
    ui: &mut egui::Ui,
    brush: &mut AlignBrush,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let mut radius = brush.radius_mm();
    let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    if ui
        .add_enabled(
            enabled,
            egui::Slider::new(&mut radius, MIN_RADIUS_MM..=MAX_RADIUS_MM)
                .suffix(mm_suffix)
                .text(
                    locale
                        .tr(crate::i18n::message_id!("align-brush-size"))
                        .as_str(),
                ),
        )
        .changed()
    {
        brush.set_radius_mm(radius);
    }
    let mut inverse = brush.is_inverse();
    if ui
        .add_enabled(
            enabled,
            egui::Checkbox::new(
                &mut inverse,
                locale
                    .tr(crate::i18n::message_id!("align-brush-inverse"))
                    .as_str(),
            ),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-brush-inverse-hint")))
        .changed()
    {
        brush.set_inverse(inverse);
    }
}

fn auto_radius(
    ui: &mut egui::Ui,
    brush: &mut AlignBrush,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    ui.add_space(2.0);
    let mut radius = brush.auto_radius_mm();
    let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    if ui
        .add_enabled(
            enabled,
            egui::Slider::new(&mut radius, MIN_RADIUS_MM..=MAX_RADIUS_MM)
                .suffix(mm_suffix)
                .text(
                    locale
                        .tr(crate::i18n::message_id!("align-brush-auto-radius"))
                        .as_str(),
                ),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-brush-auto-radius-hint")))
        .changed()
    {
        brush.set_auto_radius_mm(radius);
    }
}

#[cfg(test)]
mod tests;
