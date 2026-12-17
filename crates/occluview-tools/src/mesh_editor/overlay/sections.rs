//! Mesh editor panel sections: tab strip, selection, edit commands and close holes.

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ids::SceneKey;
use crate::ui::accessibility::{button, spin_button};
use crate::ui::icons::{AppIcon, paint};
use crate::ui::theme::{self, metrics};

use super::controls::{ToolCell, cell_row, section_heading, tool_cell};
use super::settings::{
    CLOSE_HOLES_LIMIT_MAX_MM, CLOSE_HOLES_LIMIT_MIN_MM, close_holes_limit_enabled,
    close_holes_limit_value_mm, set_close_holes_limit_enabled, set_close_holes_limit_mm,
};
use super::{EditorTab, MeshEditorAction, MeshEditorPanelState};

/// Height of one mesh editor tab header, in points.
const TAB_H: f32 = metrics::MESH_EDITOR_TAB_HEIGHT_PX;

/// Opacity of the hovered inactive tab fill.
const HOVER_TAB_FILL_OPACITY: f32 = 0.16;

/// Stroke width of the tab and close-button focus rings, in points.
const FOCUS_STROKE_PX: f32 = 1.5;

/// Stroke width of the checkbox focus ring, in points.
const CHECKBOX_FOCUS_STROKE_PX: f32 = 1.25;

/// Number of cells in the selection mode row.
const SELECTION_CELL_COLUMNS: usize = 4;

/// Number of cells in the mark command row.
const MARK_CELL_COLUMNS: usize = 3;

/// Number of cells in the edit selection command row.
const SELECTION_COMMAND_COLUMNS: usize = 4;

/// The tab strip and the window close button, as the first row of the window body.
pub(super) fn tab_strip(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    let gap = metrics::MESH_EDITOR_TAB_GAP_PX;
    let close_w = metrics::MESH_EDITOR_CLOSE_WIDTH_PX;
    let tab_w = ((ui.available_width() - close_w - gap * 2.0) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if tab_pill(
            ui,
            &locale.tr(message_id!("meshedit-tab-edit")),
            tab_w,
            state.active_tab == EditorTab::EditMesh,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::SwitchTab(EditorTab::EditMesh));
        }
        if tab_pill(
            ui,
            &locale.tr(message_id!("meshedit-tab-sculpt")),
            tab_w,
            state.active_tab == EditorTab::Sculpt,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::SwitchTab(EditorTab::Sculpt));
        }
        if close_button(ui, close_w, !state.status.busy, locale).clicked() {
            action = Some(MeshEditorAction::Cancel);
        }
    });
    action
}

fn tab_pill(ui: &mut egui::Ui, label: &str, width: f32, active: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, TAB_H), egui::Sense::click());
    let tokens = theme::ThemeTokens::from_ui(ui);
    let fill = if active {
        tokens.accent()
    } else if response.hovered() {
        tokens.accent().gamma_multiply(HOVER_TAB_FILL_OPACITY)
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
        egui::FontId::proportional(metrics::FONT_LABEL_PX),
        text,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            TAB_H * 0.5,
            egui::Stroke::new(FOCUS_STROKE_PX, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    button(&response, label, true, Some(active));
    response
}

/// Close cross cancels the session; `Done` is the only commit.
fn close_button(
    ui: &mut egui::Ui,
    size: f32,
    enabled: bool,
    locale: &LocaleManager,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, TAB_H), sense);
    let tokens = theme::ThemeTokens::from_ui(ui);
    paint(
        ui.painter(),
        rect.shrink(metrics::SPACE_2XS),
        AppIcon::Close,
        if enabled && response.hovered() {
            tokens.text()
        } else {
            tokens.text_weak()
        },
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            metrics::RADIUS_CELL_PX,
            egui::Stroke::new(FOCUS_STROKE_PX, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    let label = locale.tr(message_id!("meshedit-cancel-session"));
    button(&response, &label, enabled, None);
    response.on_hover_text(label)
}

/// Selection mode controls and the All / None / Invert commands.
pub(super) fn selection(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    section_heading(ui, locale, message_id!("meshedit-section-selection"));
    // Object pick selects whole components, so depth modes gray out.
    let depth_enabled = enabled && !state.selection.object;
    cell_row(ui, SELECTION_CELL_COLUMNS, |ui, width| {
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::Lasso,
                label: &locale.tr(message_id!("meshedit-cell-lasso")),
                tooltip: &locale.tr(message_id!("meshedit-cell-lasso-hint")),
                enabled,
                active: state.selection.lasso,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleLasso);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::Object,
                label: &locale.tr(message_id!("meshedit-cell-object")),
                tooltip: &locale.tr(message_id!("meshedit-cell-object-hint")),
                enabled,
                active: state.selection.object,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ToggleObject);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::SurfaceMode,
                label: &locale.tr(message_id!("meshedit-cell-surface")),
                tooltip: &locale.tr(message_id!("meshedit-cell-surface-hint")),
                enabled: depth_enabled,
                active: !state.selection.through_mesh,
            },
        )
        .clicked()
            && state.selection.through_mesh
        {
            action = Some(MeshEditorAction::ToggleThroughMesh);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::ThroughMode,
                label: &locale.tr(message_id!("meshedit-cell-through")),
                tooltip: &locale.tr(message_id!("meshedit-cell-through-hint")),
                enabled: depth_enabled,
                active: state.selection.through_mesh,
            },
        )
        .clicked()
            && !state.selection.through_mesh
        {
            action = Some(MeshEditorAction::ToggleThroughMesh);
        }
    });
    action.or(mark_row(ui, enabled, locale))
}

fn mark_row(ui: &mut egui::Ui, enabled: bool, locale: &LocaleManager) -> Option<MeshEditorAction> {
    let mut action = None;
    cell_row(ui, MARK_CELL_COLUMNS, |ui, width| {
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::SelectAll,
                label: &locale.tr(message_id!("meshedit-cell-all")),
                tooltip: &locale.tr(message_id!("meshedit-cell-all-hint")),
                enabled,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::SelectAll);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::SelectNone,
                label: &locale.tr(message_id!("meshedit-cell-none")),
                tooltip: &locale.tr(message_id!("meshedit-cell-none-hint")),
                enabled,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::ClearSelection);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::SelectInvert,
                label: &locale.tr(message_id!("meshedit-cell-invert")),
                tooltip: &locale.tr(message_id!("meshedit-cell-invert-hint")),
                enabled,
                active: false,
            },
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
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    let selection_enabled = enabled && state.selected_face_count > 0;
    section_heading(ui, locale, message_id!("meshedit-section-edit-selection"));
    cell_row(ui, SELECTION_COMMAND_COLUMNS, |ui, width| {
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::Delete,
                label: &locale.tr(message_id!("meshedit-cell-delete")),
                tooltip: &locale.tr(message_id!("meshedit-cell-delete-hint")),
                enabled: selection_enabled,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Delete);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::Keep,
                label: &locale.tr(message_id!("meshedit-cell-crop")),
                tooltip: &locale.tr(message_id!("meshedit-cell-crop-hint")),
                enabled: selection_enabled,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Crop);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::Cut,
                label: &locale.tr(message_id!("meshedit-cell-cut")),
                tooltip: &locale.tr(message_id!("meshedit-cell-cut-hint")),
                enabled: selection_enabled,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Cut);
        }
        if tool_cell(
            ui,
            ToolCell {
                width,
                icon: AppIcon::Separate,
                label: &locale.tr(message_id!("meshedit-cell-separate")),
                tooltip: &locale.tr(message_id!("meshedit-cell-separate-hint")),
                enabled: selection_enabled,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Separate);
        }
    });
    action
}

/// Close holes whose rims the marked faces hold, on visible layers. The
/// perimeter cap is off by default; the whole-mesh scan-border guard does not
/// apply.
pub(super) fn close_holes(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    section_heading(ui, locale, message_id!("meshedit-section-close-holes"));
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let cell_width = metrics::MESH_EDITOR_LIMIT_CELL_WIDTH_PX.min(
            (ui.available_width() - spacing).max(metrics::MESH_EDITOR_LIMIT_MIN_CELL_WIDTH_PX),
        );
        if tool_cell(
            ui,
            ToolCell {
                width: cell_width,
                icon: AppIcon::CloseHoles,
                label: &locale.tr(message_id!("meshedit-cell-close-holes")),
                tooltip: &locale.tr(message_id!("meshedit-cell-close-holes-hint")),
                enabled: enabled && state.selected_face_count > 0,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::CloseHoles);
        }
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), metrics::MESH_EDITOR_CELL_HEIGHT_PX),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| close_holes_limit_control(ui, scene_key, enabled, locale),
        );
    });
    ui.add_space(metrics::SPACE_2XS);
    action
}

fn close_holes_limit_control(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    locale: &LocaleManager,
) {
    let mut armed = close_holes_limit_enabled(ui.ctx(), scene_key);
    let mut limit = close_holes_limit_value_mm(ui.ctx(), scene_key);
    let checkbox = ui.add_enabled(enabled, egui::Checkbox::without_text(&mut armed));
    if checkbox.has_focus() {
        ui.painter().rect_stroke(
            checkbox.rect.shrink(1.0),
            metrics::RADIUS_CELL_PX,
            egui::Stroke::new(
                CHECKBOX_FOCUS_STROKE_PX,
                theme::ThemeTokens::from_ui(ui).accent(),
            ),
            egui::StrokeKind::Inside,
        );
    }
    checkbox.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            enabled,
            armed,
            locale.tr(message_id!("meshedit-limit-label")),
        )
    });
    checkbox.on_hover_text(locale.tr(message_id!("meshedit-limit-checkbox-hint")));
    ui.label(
        egui::RichText::new(locale.tr(message_id!("meshedit-limit-label")))
            .size(metrics::FONT_SMALL_PX)
            .weak(),
    );
    let drag_value = ui.add_enabled(
        enabled && armed,
        egui::DragValue::new(&mut limit)
            .range(CLOSE_HOLES_LIMIT_MIN_MM..=CLOSE_HOLES_LIMIT_MAX_MM)
            .speed(0.5)
            .suffix(format!(" {}", locale.tr(message_id!("unit-mm-suffix")))),
    );
    spin_button(
        &drag_value,
        &locale.tr(message_id!("meshedit-limit-value")),
        enabled && armed,
    );
    drag_value.on_hover_text(locale.tr(message_id!("meshedit-limit-drag-hint")));
    set_close_holes_limit_enabled(ui.ctx(), scene_key, armed);
    set_close_holes_limit_mm(ui.ctx(), scene_key, limit);
}
