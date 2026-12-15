//! Mesh editor panel sections: tab strip, selection, edit commands and close holes.

use eframe::egui;

use super::controls::{cell_row, section_heading, tool_cell, ROW_H};
use super::{EditorTab, MeshEditorAction, MeshEditorPanelState};
use crate::app::workspace::id::SceneKey;
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme::{self, RADIUS_CELL};

const TAB_H: f32 = 28.0;

/// The tab strip and the window close button, as the first row of the window body.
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

fn tab_pill(ui: &mut egui::Ui, label: &str, width: f32, active: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, TAB_H), egui::Sense::click());
    let tokens = ui_theme::ThemeTokens::from_ui(ui);
    let fill = if active {
        tokens.accent()
    } else if response.hovered() {
        tokens.accent().gamma_multiply(0.16)
    } else {
        egui::Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, TAB_H * 0.5, fill);
    let text = if active {
        tokens.on_accent()
    } else {
        tokens.text_weak()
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
            egui::Stroke::new(1.5_f32, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    crate::ui::accessibility::button(&response, label, true, Some(active));
    response
}

/// Close cross cancels the session; `Done` is the only commit.
fn close_button(
    ui: &mut egui::Ui,
    size: f32,
    locale: &crate::i18n::LocaleManager,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, TAB_H), egui::Sense::click());
    let tokens = ui_theme::ThemeTokens::from_ui(ui);
    crate::ui::icons::paint(
        ui.painter(),
        rect.shrink(3.0),
        AppIcon::Close,
        if response.hovered() {
            tokens.text()
        } else {
            tokens.text_weak()
        },
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            RADIUS_CELL,
            egui::Stroke::new(1.5_f32, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    let label = locale.tr(crate::i18n::message_id!("meshedit-cancel-session"));
    crate::ui::accessibility::button(&response, &label, true, None);
    response.on_hover_text(label)
}

/// Selection mode controls and the All / None / Invert commands.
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
    // Object pick selects whole components, so depth modes gray out.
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

/// Destructive, selection-scoped commands, disabled until something is marked.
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

/// Close holes whose rims the marked faces hold, on visible layers. The
/// perimeter cap is off by default; a selected fill is bounded by the edge cap
/// and the perimeter cap, and the whole-mesh scan-border guard does not apply.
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

fn close_holes_limit_control(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) {
    let mut armed = super::close_holes_limit_enabled(ui.ctx(), scene_key);
    let mut limit = super::close_holes_limit_value_mm(ui.ctx(), scene_key);
    let checkbox = ui.add_enabled(enabled, egui::Checkbox::without_text(&mut armed));
    if checkbox.has_focus() {
        ui.painter().rect_stroke(
            checkbox.rect.shrink(1.0),
            RADIUS_CELL,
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
    super::set_close_holes_limit_mm(ui.ctx(), scene_key, limit);
}
