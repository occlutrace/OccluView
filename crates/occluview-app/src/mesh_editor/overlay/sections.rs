//! Mesh editor panel sections: tab strip, selection, edit commands, close holes
//! and sculpt controls. Command cells emit at most one `MeshEditorAction`; tip
//! and hole-limit controls update scene state directly.

use eframe::egui;

use super::{EditorTab, MeshEditorAction, MeshEditorPanelState};
use crate::app::workspace::id::SceneKey;
use crate::mesh_editor::icons::{self, CELL_ROUNDING};
use crate::sculpt::sculpt_tool::{SculptTip, SculptToolKind};
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;

/// Height of the tab strip and the tabs.
const TAB_H: f32 = 28.0;

/// Height of one tool cell (glyph over caption); text buttons share it so rows
/// align.
pub(super) const ROW_H: f32 = 46.0;

/// The Sculpt / Mesh Editing tab strip plus the window close button. Doubles as
/// the window's top bar (the native title bar is off).
pub(super) fn tab_strip(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    let gap = 4.0;
    let close_w = 24.0;
    let tab_w = ((ui.available_width() - close_w - gap * 2.0) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if tab_pill(
            ui,
            &locale.tr(crate::i18n::message_id!("meshedit-tab-edit")),
            tab_w,
            state.active_tab == EditorTab::EditMesh,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::SwitchTab(EditorTab::EditMesh));
        }
        if tab_pill(
            ui,
            &locale.tr(crate::i18n::message_id!("meshedit-tab-sculpt")),
            tab_w,
            state.active_tab == EditorTab::Sculpt,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::SwitchTab(EditorTab::Sculpt));
        }
        if close_button(ui, close_w, locale).clicked() {
            action = Some(MeshEditorAction::Cancel);
        }
    });
    action
}

/// One rounded tab pill: accent-filled when active, a faint accent wash on hover.
fn tab_pill(ui: &mut egui::Ui, label: &str, width: f32, active: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, TAB_H), egui::Sense::click());
    let fill = if active {
        ui_theme::ThemeTokens::from_ui(ui).accent()
    } else if response.hovered() {
        ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.16)
    } else {
        egui::Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, TAB_H * 0.5, fill);
    let text = if active {
        ui_theme::ThemeTokens::from_ui(ui).on_accent()
    } else {
        ui_theme::ThemeTokens::from_ui(ui).text_weak()
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.0),
        text,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            TAB_H * 0.5,
            egui::Stroke::new(1.5_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    crate::ui::accessibility::button(&response, label, true, Some(active));
    response
}

/// The window close cross cancels the session; `Done` is the only commit.
fn close_button(
    ui: &mut egui::Ui,
    size: f32,
    locale: &crate::i18n::LocaleManager,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, TAB_H), egui::Sense::click());
    crate::ui::icons::paint(
        ui.painter(),
        rect.shrink(3.0),
        AppIcon::Close,
        if response.hovered() {
            ui_theme::ThemeTokens::from_ui(ui).text()
        } else {
            ui_theme::ThemeTokens::from_ui(ui).text_weak()
        },
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            CELL_ROUNDING,
            egui::Stroke::new(1.5_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    let label = locale.tr(crate::i18n::message_id!("meshedit-cancel-session"));
    crate::ui::accessibility::button(&response, &label, true, None);
    response.on_hover_text(label)
}

/// Selection mode (lasso, surface/through radio pair) and the All / None /
/// Invert commands.
pub(super) fn selection(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    section_heading(
        ui,
        locale,
        crate::i18n::message_id!("meshedit-section-selection"),
    );
    // Surface / Through refine Lasso and Marquee, but not Object (a whole
    // connected component is picked regardless of facing), so they grey out
    // while Object pick is armed.
    let depth_enabled = enabled && !state.object_mode;
    cell_row(ui, 4, |ui, width| {
        if tool_cell(
            ui,
            width,
            AppIcon::Lasso,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-lasso")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-lasso-hint")),
            enabled,
            state.lasso_armed,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleLasso);
        }
        // Object pick: click one whole object of a multi-object STL. Mutually
        // exclusive with Lasso; both fall back to the marquee when toggled off.
        if tool_cell(
            ui,
            width,
            AppIcon::Object,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-object")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-object-hint")),
            enabled,
            state.object_mode,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleObject);
        }
        // Surface / Through are a radio pair: clicking the inactive one flips
        // the mode, clicking the active one is a no-op.
        if tool_cell(
            ui,
            width,
            AppIcon::SurfaceMode,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-surface")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-surface-hint")),
            depth_enabled,
            !state.through_mesh,
        )
        .clicked()
            && state.through_mesh
        {
            action = Some(MeshEditorAction::ToggleThroughMesh);
        }
        if tool_cell(
            ui,
            width,
            AppIcon::ThroughMode,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-through")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-through-hint")),
            depth_enabled,
            state.through_mesh,
        )
        .clicked()
            && !state.through_mesh
        {
            action = Some(MeshEditorAction::ToggleThroughMesh);
        }
    });
    action.or(mark_row(ui, enabled, locale))
}

/// The All / None / Invert bulk-marking row.
fn mark_row(
    ui: &mut egui::Ui,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    cell_row(ui, 3, |ui, width| {
        if tool_cell(
            ui,
            width,
            AppIcon::SelectAll,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-all")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-all-hint")),
            enabled,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::SelectAll);
        }
        if tool_cell(
            ui,
            width,
            AppIcon::SelectNone,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-none")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-none-hint")),
            enabled,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ClearSelection);
        }
        if tool_cell(
            ui,
            width,
            AppIcon::SelectInvert,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-invert")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-invert-hint")),
            enabled,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::InvertSelection);
        }
    });
    action
}

/// Destructive, selection-scoped commands (Delete / Crop / Cut / Divide),
/// disabled until something is marked.
pub(super) fn selection_commands(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    let selection_enabled = enabled && state.selected_face_count > 0;
    section_heading(
        ui,
        locale,
        crate::i18n::message_id!("meshedit-section-edit-selection"),
    );
    cell_row(ui, 4, |ui, width| {
        if tool_cell(
            ui,
            width,
            AppIcon::Delete,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-delete")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-delete-hint")),
            selection_enabled,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Delete);
        }
        if tool_cell(
            ui,
            width,
            AppIcon::Keep,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-crop")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-crop-hint")),
            selection_enabled,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Crop);
        }
        if tool_cell(
            ui,
            width,
            AppIcon::Cut,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-cut")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-cut-hint")),
            selection_enabled,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Cut);
        }
        if tool_cell(
            ui,
            width,
            AppIcon::Separate,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-separate")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-separate-hint")),
            selection_enabled,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Separate);
        }
    });
    action
}

/// Repair safe interior holes surrounded by marked faces on visible layers. The
/// optional perimeter limit is off by default because the kernel already protects
/// outer scan borders.
pub(super) fn close_holes(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    section_heading(
        ui,
        locale,
        crate::i18n::message_id!("meshedit-section-close-holes"),
    );
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let cell_width = 92.0_f32.min((ui.available_width() - spacing).max(56.0));
        if tool_cell(
            ui,
            cell_width,
            AppIcon::CloseHoles,
            &locale.tr(crate::i18n::message_id!("meshedit-cell-close-holes")),
            &locale.tr(crate::i18n::message_id!("meshedit-cell-close-holes-hint")),
            enabled && state.selected_face_count > 0,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::CloseHoles);
        }
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ROW_H),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| close_holes_limit_control(ui, scene_key, enabled, locale),
        );
    });
    ui.add_space(2.0);
    action
}

/// Sculpt controls: the Add/Remove knife (Shift carves), the Smooth relaxer
/// (Shift forces), the tip stamps, and the shared size and strength sliders.
/// Arming a tool takes the primary drag from the selection gestures.
pub(super) fn sculpt(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    section_heading(
        ui,
        locale,
        crate::i18n::message_id!("meshedit-section-sculpt"),
    );
    cell_row(ui, 2, |ui, width| {
        if tool_cell(
            ui,
            width,
            AppIcon::SculptAdd,
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-addremove")),
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-addremove-hint")),
            enabled,
            state.sculpt_armed == Some(SculptToolKind::AddRemove),
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleSculpt(SculptToolKind::AddRemove));
        }
        if tool_cell(
            ui,
            width,
            AppIcon::Smooth,
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-smooth")),
            &locale.tr(crate::i18n::message_id!("meshedit-sculpt-smooth-hint")),
            enabled,
            state.sculpt_armed == Some(SculptToolKind::Smooth),
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleSculpt(SculptToolKind::Smooth));
        }
    });
    sculpt_tip_row(ui, scene_key, enabled, locale);
    sculpt_settings_row(ui, scene_key, enabled, state.sculpt_armed, locale);
    action
}

/// One cell per tip stamp. The tip changes the dab's shape, so the row sits
/// between the brush selector and the size sliders it is used with.
fn sculpt_tip_row(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let ctx = ui.ctx().clone();
    let selected = super::sculpt_tip(&ctx, scene_key);
    section_heading(
        ui,
        locale,
        crate::i18n::message_id!("meshedit-section-sculpt-tip"),
    );
    cell_row(ui, SculptTip::ALL.len(), |ui, width| {
        for tip in SculptTip::ALL {
            if tool_cell(
                ui,
                width,
                tip_icon(tip),
                &locale.tr(tip.label_key()),
                &locale.tr(tip.hint_key()),
                enabled,
                selected == tip,
            )
            .clicked()
            {
                super::set_sculpt_tip(&ctx, scene_key, tip);
            }
        }
    });
}

fn tip_icon(tip: SculptTip) -> AppIcon {
    match tip {
        SculptTip::Ball => AppIcon::TipBall,
        SculptTip::Knife => AppIcon::TipKnife,
        SculptTip::Cylinder => AppIcon::TipCylinder,
    }
}

/// Per-scene brush radius in millimetres and mode-specific strength.
fn sculpt_settings_row(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    armed: Option<SculptToolKind>,
    locale: &crate::i18n::LocaleManager,
) {
    let ctx = ui.ctx().clone();
    let tip = super::sculpt_tip(&ctx, scene_key);
    let kind = armed.unwrap_or(SculptToolKind::AddRemove);
    let (radius_min, radius_max) = tip.radius_range_mm();
    let (strength_min, strength_max) = kind.strength_range();
    let mut radius = super::sculpt_radius_mm(&ctx, scene_key, tip);
    let mut strength = super::sculpt_strength(&ctx, scene_key, kind);
    let number_format = locale.number_format();
    let radius_label = format!("{} mm", number_format.decimal(f64::from(radius), 2));
    let strength_label = format!("{}%", number_format.decimal(f64::from(strength * 100.0), 0));
    let radius_changed = sculpt_slider_row(
        ui,
        enabled,
        SculptSliderControl {
            label: &locale.tr(crate::i18n::message_id!("meshedit-slider-size")),
            value: &mut radius,
            value_label: radius_label,
            range: radius_min..=radius_max,
            step: SculptTip::radius_step_mm(),
            tooltip: &locale.tr(crate::i18n::message_id!("meshedit-slider-size-hint")),
        },
    )
    .changed();
    ui.add_space(2.0);
    let strength_changed = sculpt_slider_row(
        ui,
        enabled,
        SculptSliderControl {
            label: &locale.tr(crate::i18n::message_id!("meshedit-slider-force")),
            value: &mut strength,
            value_label: strength_label,
            range: strength_min..=strength_max,
            step: kind.strength_step(),
            tooltip: &locale.tr(crate::i18n::message_id!("meshedit-slider-force-hint")),
        },
    )
    .changed();
    if radius_changed {
        super::set_sculpt_radius_mm(&ctx, scene_key, tip, radius);
    }
    if strength_changed {
        super::set_sculpt_strength(&ctx, scene_key, kind, strength);
    }
    ui.add_space(2.0);
}

struct SculptSliderControl<'a> {
    label: &'a str,
    value: &'a mut f32,
    value_label: String,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    tooltip: &'a str,
}

fn sculpt_slider_row(
    ui: &mut egui::Ui,
    enabled: bool,
    control: SculptSliderControl<'_>,
) -> egui::Response {
    let row_height = ui.spacing().interact_size.y;
    // Caption on its own line; the rail keeps the full content width.
    let slider_width = sculpt_slider_width(ui.available_width());
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(control.label).size(11.0).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(&control.value_label).size(11.0).weak());
        });
    });
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            // `Slider` sizes itself from `ui.spacing().slider_width`, which
            // `add_sized` does not update; the default would hold the rail at
            // egui's 100 px.
            ui.spacing_mut().slider_width = slider_width;
            ui.add_sized(
                [slider_width, row_height],
                egui::Slider::new(control.value, control.range)
                    .clamping(egui::SliderClamping::Edits)
                    .show_value(false)
                    .step_by(f64::from(control.step))
                    .trailing_fill(true),
            )
        })
        .inner;
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.shrink(1.0),
            CELL_ROUNDING,
            egui::Stroke::new(1.25_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::slider(enabled, f64::from(*control.value), control.label)
    });
    response.on_hover_text(control.tooltip)
}

/// Full available content width for the slider rail; negative input clamps to
/// zero.
fn sculpt_slider_width(available_width: f32) -> f32 {
    available_width.max(0.0)
}

fn close_holes_limit_control(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let id = super::close_holes_limit_id(scene_key);
    let mut armed = super::close_holes_limit_enabled(ui.ctx(), scene_key);
    let mut limit = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(id))
        .unwrap_or(super::CLOSE_HOLES_LIMIT_DEFAULT_MM);
    let checkbox = ui.add_enabled(enabled, egui::Checkbox::without_text(&mut armed));
    if checkbox.has_focus() {
        ui.painter().rect_stroke(
            checkbox.rect.shrink(1.0),
            CELL_ROUNDING,
            egui::Stroke::new(1.25_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    checkbox.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            enabled,
            armed,
            locale.tr(crate::i18n::message_id!("meshedit-limit-label")),
        )
    });
    checkbox.on_hover_text(locale.tr(crate::i18n::message_id!("meshedit-limit-checkbox-hint")));
    ui.label(
        egui::RichText::new(locale.tr(crate::i18n::message_id!("meshedit-limit-label")))
            .size(11.0)
            .weak(),
    );
    let drag_value = ui.add_enabled(
        enabled && armed,
        egui::DragValue::new(&mut limit)
            .range(super::CLOSE_HOLES_LIMIT_MIN_MM..=super::CLOSE_HOLES_LIMIT_MAX_MM)
            .speed(0.5)
            .suffix(" mm"),
    );
    drag_value.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::DragValue,
            enabled && armed,
            locale.tr(crate::i18n::message_id!("meshedit-limit-value")),
        )
    });
    drag_value.on_hover_text(locale.tr(crate::i18n::message_id!("meshedit-limit-drag-hint")));
    super::set_close_holes_limit_enabled(ui.ctx(), scene_key, armed);
    ui.ctx().data_mut(|data| data.insert_temp(id, limit));
}

fn section_heading(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    title_key: crate::i18n::MessageId,
) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let label_color = ui.visuals().weak_text_color();
        ui.label(
            egui::RichText::new(locale.tr(title_key))
                .size(10.0)
                .color(label_color),
        );
        let avail = ui.available_width();
        if avail > 6.0 {
            let hairline = ui.visuals().widgets.noninteractive.bg_stroke;
            let (line_rect, _) =
                ui.allocate_exact_size(egui::vec2(avail, 1.0), egui::Sense::hover());
            ui.painter()
                .hline(line_rect.x_range(), line_rect.center().y, hairline);
        }
    });
    ui.add_space(2.0);
}

/// Split a row of `available` width into `count` equal columns separated by
/// `spacing`, never narrower than the 24 px minimum.
#[allow(clippy::cast_precision_loss)]
fn cell_width(available: f32, count: usize, spacing: f32) -> f32 {
    // Row counts are tiny (2-4 controls); the cast is exact.
    let denominator = count.max(1) as f32;
    ((available - spacing * (denominator - 1.0)) / denominator).max(24.0)
}

/// Lay out `count` equal-width controls on one row. The closure receives the
/// per-control width so every group renders as an aligned grid.
fn cell_row(ui: &mut egui::Ui, count: usize, add_contents: impl FnOnce(&mut egui::Ui, f32)) {
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let width = cell_width(ui.available_width(), count, spacing);
        add_contents(ui, width);
    });
    ui.add_space(2.0);
}

/// One icon tool cell of the given width and the shared row height.
#[allow(clippy::too_many_arguments)]
pub(super) fn tool_cell(
    ui: &mut egui::Ui,
    width: f32,
    glyph: AppIcon,
    label: &str,
    tooltip: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    icons::icon_button(
        ui,
        egui::vec2(width, ROW_H),
        glyph,
        label,
        tooltip,
        enabled,
        active,
    )
}

/// A text-only session button at `ROW_H`. `primary` renders the solid accent
/// commit style used by `Done`.
pub(super) fn text_button(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let button = if primary {
        egui::Button::new(
            egui::RichText::new(label)
                .color(ui_theme::ThemeTokens::from_ui(ui).on_accent())
                .strong(),
        )
        .fill(ui_theme::ThemeTokens::from_ui(ui).accent())
        .corner_radius(CELL_ROUNDING)
    } else {
        egui::Button::new(label).corner_radius(CELL_ROUNDING)
    }
    .min_size(egui::vec2(width, ROW_H));
    ui.add_enabled(enabled, button)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cell_width_splits_a_row_into_equal_columns() {
        let width = cell_width(212.0, 4, 6.0);
        // (212 - 3*6) / 4 = 48.5.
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
    fn sculpt_slider_uses_the_full_panel_width() {
        assert!((sculpt_slider_width(212.0) - 212.0).abs() < f32::EPSILON);
        assert!(sculpt_slider_width(0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn sculpt_slider_widget_really_uses_the_full_panel_width() {
        let mut value = 0.75;
        let mut slider_rect = egui::Rect::NOTHING;
        egui::__run_test_ui(|ui| {
            ui.set_width(212.0);
            slider_rect = sculpt_slider_row(
                ui,
                true,
                SculptSliderControl {
                    label: "Size",
                    value: &mut value,
                    value_label: "0.75 mm".to_string(),
                    range: 0.25..=4.0,
                    step: 0.05,
                    tooltip: "Size",
                },
            )
            .rect;
        });
        assert!(
            (slider_rect.width() - 212.0).abs() < 0.01,
            "visible sculpt rail is {} px, expected the full 212 px panel",
            slider_rect.width()
        );
    }

    #[test]
    fn every_group_renders_across_states_without_panicking() {
        let states = [
            MeshEditorPanelState::default(),
            MeshEditorPanelState {
                selected_face_count: 5,
                can_undo: true,
                can_redo: true,
                lasso_armed: true,
                object_mode: false,
                through_mesh: true,
                sculpt_armed: None,
                dirty: true,
                busy: false,
                sculpt_pending: false,
                active_tab: EditorTab::Sculpt,
            },
            MeshEditorPanelState {
                object_mode: true,
                ..Default::default()
            },
            MeshEditorPanelState {
                sculpt_armed: Some(SculptToolKind::Smooth),
                ..Default::default()
            },
            MeshEditorPanelState {
                busy: true,
                ..Default::default()
            },
        ];
        for state in states {
            let enabled = !state.busy && !state.sculpt_pending;
            let locale = crate::i18n::LocaleManager::for_tests();
            egui::__run_test_ui(|ui| {
                ui.set_width(212.0);
                let _ = tab_strip(ui, &state, &locale);
                let _ = selection(ui, &state, enabled, &locale);
                let _ = selection_commands(ui, &state, enabled, &locale);
                let _ = close_holes(ui, SceneKey::INITIAL, &state, enabled, &locale);
                let _ = sculpt(ui, SceneKey::INITIAL, &state, enabled, &locale);
                super::super::session::status_line(ui, &state, &locale);
                let _ = super::super::session::commit_bar(ui, &state, !state.busy, &locale);
            });
        }
    }
}
