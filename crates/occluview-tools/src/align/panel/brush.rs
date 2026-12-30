//! The Brush tool window for excluding parts from matching, opened from the
//! Exclude switch.

use eframe::egui;

use crate::align::brush::{AlignBrush, BrushTarget, MAX_RADIUS_MM, MIN_RADIUS_MM};
use crate::align::markings::{AlignSide, MaskCommand};
use crate::align::panel::roles::AlignRoles;
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, ButtonKind, Segment, SliderRow};

/// Radius step of the brush sliders, in millimeters.
const RADIUS_STEP_MM: f64 = 0.01;
/// Width of the Brush window in points.
const WINDOW_WIDTH: f32 = 236.0;

/// Digits shown in the millimetre value readouts.
const VALUE_DECIMALS: usize = 2;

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
    /// Rows in the Layers overlay, which the window opens clear of.
    pub layer_count: usize,
    /// Mutable brush settings edited by the window.
    pub brush: &'a mut AlignBrush,
    /// Role names shown beside the moving and fixed targets, when known.
    pub roles: Option<&'a AlignRoles>,
    /// Whether the controls accept operator input.
    pub enabled: bool,
    /// Locale for the window's labels.
    pub locale: &'a crate::i18n::LocaleManager,
}

/// Beside the Align window, below the Layers overlay when the two would overlap.
fn brush_default_pos(viewport_rect: egui::Rect, layer_count: usize) -> egui::Pos2 {
    let align_left = crate::align::panel::panel_default_pos(viewport_rect, layer_count).x;
    let left = align_left - theme::metrics::SPACE_XL - WINDOW_WIDTH;
    let layers = crate::layers_overlay::layer_overlay_rect(viewport_rect, layer_count);
    let top = if left < layers.right() + theme::metrics::SPACE_M {
        layers.bottom() + theme::metrics::SPACE_L
    } else {
        viewport_rect.top() + theme::metrics::SPACE_XL
    };
    egui::pos2(left, top)
}

/// Show the Brush window; returns what the operator asked for.
pub fn show(
    ctx: &egui::Context,
    scope: egui::Id,
    view: BrushPanelView<'_>,
) -> Option<BrushPanelAction> {
    let mut action = None;
    let mut open = true;
    let shown = theme::window(
        theme::ThemeTokens::from_context(ctx),
        view.locale
            .tr(crate::i18n::message_id!("align-brush-title")),
        WINDOW_WIDTH,
    )
    .id(scope.with("occluview_align_brush_window"))
    .open(&mut open)
    .close_label(
        view.locale
            .tr(crate::i18n::message_id!("align-brush-close")),
    )
    .default_pos(brush_default_pos(view.viewport_rect, view.layer_count))
    .constrain_to(view.viewport_rect)
    .show(ctx, |ui| {
        action = theme::window_contents(ui, view.viewport_rect.height(), |ui| {
            body(ui, view.brush, view.roles, view.enabled, view.locale)
        });
    });
    if let Some(shown) = shown {
        theme::ring_window_title(ctx, &shown.response);
    }
    if open {
        action
    } else {
        action.or(Some(BrushPanelAction::Close))
    }
}

fn body(
    ui: &mut egui::Ui,
    brush: &mut AlignBrush,
    roles: Option<&AlignRoles>,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<BrushPanelAction> {
    if let Some(roles) = roles {
        mesh_selection(ui, brush, roles, enabled, locale);
    }
    let action = mask_commands(ui, enabled, locale);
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
    let hints: Vec<String> = BrushTarget::ALL
        .iter()
        .map(|target| match target {
            BrushTarget::Both => locale.tr(crate::i18n::message_id!("align-brush-both-hint")),
            BrushTarget::Moving => roles.side_name(AlignSide::Moving),
            BrushTarget::Fixed => roles.side_name(AlignSide::Fixed),
        })
        .collect();
    let labels: Vec<String> = BrushTarget::ALL
        .iter()
        .map(|target| {
            locale.tr(match target {
                BrushTarget::Both => crate::i18n::message_id!("align-brush-both"),
                BrushTarget::Moving => crate::i18n::message_id!("align-brush-moving"),
                BrushTarget::Fixed => crate::i18n::message_id!("align-brush-fixed"),
            })
        })
        .collect();
    let segments: Vec<Segment<'_>> = BrushTarget::ALL
        .iter()
        .enumerate()
        .map(|(index, target)| Segment {
            icon: None,
            label: &labels[index],
            tooltip: Some(&hints[index]),
            enabled,
            active: brush.target() == *target,
        })
        .collect();
    theme::section(
        ui,
        locale,
        crate::i18n::message_id!("align-brush-mesh-selection"),
        |ui| {
            // Both on its own row, the two scans side by side under it, at any
            // language width.
            let (both, scans) = segments.split_at(1);
            let picked = theme::segmented(ui, both);
            ui.add_space(theme::metrics::WINDOW_ROW_GAP_PX - ui.spacing().item_spacing.y);
            let picked = picked.or(theme::segmented(ui, scans).map(|index| index + 1));
            if let Some(target) = picked.and_then(|index| BrushTarget::ALL.get(index)) {
                brush.set_target(*target);
            }
        },
    );
}

/// The four whole-mesh commands as a two by two grid.
fn mask_commands(
    ui: &mut egui::Ui,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<BrushPanelAction> {
    let mut action = None;
    let width = ((ui.available_width() - theme::metrics::WINDOW_ROW_GAP_PX) * 0.5).max(1.0);
    for row in MaskCommand::ALL.chunks(2) {
        ui.horizontal(|ui| {
            for &command in row {
                // Exhaustive match so a new command fails to build instead of drawing nothing.
                let icon = match command {
                    MaskCommand::FitEverywhere => AppIcon::SelectNone,
                    MaskCommand::FitNowhere => AppIcon::SelectAll,
                    MaskCommand::InvertMarkings => AppIcon::SelectInvert,
                    MaskCommand::MarkAutomatic => AppIcon::AlignFit,
                };
                let label = locale.tr(command.label_key());
                let button = theme::window_button_sized(
                    ui,
                    width,
                    Some(icon),
                    &label,
                    ButtonKind::Quiet,
                    enabled,
                )
                .on_hover_text(locale.tr(command.hint_key()));
                if button.clicked() {
                    action = Some(BrushPanelAction::Mask(command));
                }
            }
        });
    }
    action
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Slider values are stored as f32 millimetres after an f64 range step."
)]
fn brush_size(
    ui: &mut egui::Ui,
    brush: &mut AlignBrush,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    let mut value = f64::from(brush.radius_mm());
    let label = locale.tr(crate::i18n::message_id!("align-brush-size"));
    let value_text = format!(
        "{}{}",
        locale.number_format().decimal(value, VALUE_DECIMALS),
        mm_suffix
    );
    let change = theme::slider_row(
        ui,
        SliderRow {
            label: &label,
            value: &mut value,
            range: f64::from(MIN_RADIUS_MM)..=f64::from(MAX_RADIUS_MM),
            step: RADIUS_STEP_MM,
            value_text,
            enabled,
            tooltip: None,
        },
    );
    if change.changed {
        brush.set_radius_mm(value as f32);
    }
    let inverse = brush.is_inverse();
    let inverse_label = locale.tr(crate::i18n::message_id!("align-brush-inverse"));
    let inverse_hint = locale.tr(crate::i18n::message_id!("align-brush-inverse-hint"));
    let segment = Segment {
        icon: Some(AppIcon::MaskBrush),
        label: &inverse_label,
        tooltip: Some(&inverse_hint),
        enabled,
        active: inverse,
    };
    let width = ui.available_width();
    if theme::toggle_cell(ui, width, &segment).clicked() && enabled {
        brush.set_inverse(!inverse);
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Slider values are stored as f32 millimetres after an f64 range step."
)]
fn auto_radius(
    ui: &mut egui::Ui,
    brush: &mut AlignBrush,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let mut value = f64::from(brush.auto_radius_mm());
    let mm_suffix = format!(" {}", locale.tr(crate::i18n::message_id!("unit-mm-suffix")));
    let label = locale.tr(crate::i18n::message_id!("align-brush-auto-radius"));
    let hint = locale.tr(crate::i18n::message_id!("align-brush-auto-radius-hint"));
    let value_text = format!(
        "{}{}",
        locale.number_format().decimal(value, VALUE_DECIMALS),
        mm_suffix
    );
    let change = theme::slider_row(
        ui,
        SliderRow {
            label: &label,
            value: &mut value,
            range: f64::from(MIN_RADIUS_MM)..=f64::from(MAX_RADIUS_MM),
            step: RADIUS_STEP_MM,
            value_text,
            enabled,
            tooltip: Some(&hint),
        },
    );
    if change.changed {
        brush.set_auto_radius_mm(value as f32);
    }
}

#[cfg(test)]
mod tests;
