//! Mesh editor panel sections: tab strip, selection, edit commands and close holes.

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ids::SceneKey;
use crate::ui::accessibility::spin_button;
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, Segment, ThemeTokens, metrics};

use super::controls::{ToolCell, cell_row, tool_cell};
use super::settings::{
    CLOSE_HOLES_LIMIT_MAX_MM, CLOSE_HOLES_LIMIT_MIN_MM, close_holes_limit_enabled,
    close_holes_limit_value_mm, set_close_holes_limit_enabled, set_close_holes_limit_mm,
};
use super::{EditorTab, MeshEditorAction, MeshEditorPanelState};

/// Index of the fourth cell of a command row.
const FOURTH_CELL: usize = 3;
/// Smallest width of the close-holes button, in points.
const CLOSE_HOLES_WIDTH_PX: f32 = 92.0;
/// Stroke width of the checkbox focus ring, in points.
const CHECKBOX_FOCUS_STROKE_PX: f32 = 1.25;

/// The tab strip as the first row of the window body.
pub(super) fn tab_strip(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let edit = locale.tr(message_id!("meshedit-tab-edit"));
    let sculpt = locale.tr(message_id!("meshedit-tab-sculpt"));
    let segments = [
        Segment::new(&edit, state.active_tab == EditorTab::EditMesh).with_icon(AppIcon::EditMesh),
        Segment::new(&sculpt, state.active_tab == EditorTab::Sculpt).with_icon(AppIcon::SculptAdd),
    ];
    theme::segmented(ui, &segments).map(|index| {
        let tab = if index == 0 {
            EditorTab::EditMesh
        } else {
            EditorTab::Sculpt
        };
        MeshEditorAction::SwitchTab(tab)
    })
}

/// Selection mode controls and the All / None / Invert commands.
pub(super) fn selection(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    theme::section(
        ui,
        locale,
        message_id!("meshedit-section-selection"),
        |ui| {
            let lasso = locale.tr(message_id!("meshedit-cell-lasso"));
            let lasso_hint = locale.tr(message_id!("meshedit-cell-lasso-hint"));
            let object = locale.tr(message_id!("meshedit-cell-object"));
            let object_hint = locale.tr(message_id!("meshedit-cell-object-hint"));
            let surface = locale.tr(message_id!("meshedit-cell-surface"));
            let surface_hint = locale.tr(message_id!("meshedit-cell-surface-hint"));
            let through = locale.tr(message_id!("meshedit-cell-through"));
            let through_hint = locale.tr(message_id!("meshedit-cell-through-hint"));
            let depth_enabled = enabled && !state.selection.object;
            let segments = [
                Segment {
                    icon: Some(AppIcon::Lasso),
                    label: &lasso,
                    tooltip: Some(&lasso_hint),
                    enabled,
                    active: state.selection.lasso,
                },
                Segment {
                    icon: Some(AppIcon::Object),
                    label: &object,
                    tooltip: Some(&object_hint),
                    enabled,
                    active: state.selection.object,
                },
                Segment {
                    icon: Some(AppIcon::SurfaceMode),
                    label: &surface,
                    tooltip: Some(&surface_hint),
                    enabled: depth_enabled,
                    active: !state.selection.through_mesh,
                },
                Segment {
                    icon: Some(AppIcon::ThroughMode),
                    label: &through,
                    tooltip: Some(&through_hint),
                    enabled: depth_enabled,
                    active: state.selection.through_mesh,
                },
            ];
            let action = match theme::segmented(ui, &segments) {
                Some(0) => Some(MeshEditorAction::ToggleLasso),
                Some(1) => Some(MeshEditorAction::ToggleObject),
                Some(2) if state.selection.through_mesh => {
                    Some(MeshEditorAction::ToggleThroughMesh)
                }
                Some(FOURTH_CELL) if !state.selection.through_mesh => {
                    Some(MeshEditorAction::ToggleThroughMesh)
                }
                _ => None,
            };
            action.or_else(|| mark_row(ui, enabled, locale))
        },
    )
}

fn mark_row(ui: &mut egui::Ui, enabled: bool, locale: &LocaleManager) -> Option<MeshEditorAction> {
    let all = locale.tr(message_id!("meshedit-cell-all"));
    let all_hint = locale.tr(message_id!("meshedit-cell-all-hint"));
    let none = locale.tr(message_id!("meshedit-cell-none"));
    let none_hint = locale.tr(message_id!("meshedit-cell-none-hint"));
    let invert = locale.tr(message_id!("meshedit-cell-invert"));
    let invert_hint = locale.tr(message_id!("meshedit-cell-invert-hint"));
    let segments = [
        Segment {
            icon: Some(AppIcon::SelectAll),
            label: &all,
            tooltip: Some(&all_hint),
            enabled,
            active: false,
        },
        Segment {
            icon: Some(AppIcon::SelectNone),
            label: &none,
            tooltip: Some(&none_hint),
            enabled,
            active: false,
        },
        Segment {
            icon: Some(AppIcon::SelectInvert),
            label: &invert,
            tooltip: Some(&invert_hint),
            enabled,
            active: false,
        },
    ];
    match theme::segmented(ui, &segments) {
        Some(0) => Some(MeshEditorAction::SelectAll),
        Some(1) => Some(MeshEditorAction::ClearSelection),
        Some(2) => Some(MeshEditorAction::InvertSelection),
        _ => None,
    }
}

/// Destructive, selection-scoped commands, disabled until something is marked.
pub(super) fn selection_commands(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    theme::section(
        ui,
        locale,
        message_id!("meshedit-section-edit-selection"),
        |ui| {
            let delete = locale.tr(message_id!("meshedit-cell-delete"));
            let delete_hint = locale.tr(message_id!("meshedit-cell-delete-hint"));
            let crop = locale.tr(message_id!("meshedit-cell-crop"));
            let crop_hint = locale.tr(message_id!("meshedit-cell-crop-hint"));
            let cut = locale.tr(message_id!("meshedit-cell-cut"));
            let cut_hint = locale.tr(message_id!("meshedit-cell-cut-hint"));
            let separate = locale.tr(message_id!("meshedit-cell-separate"));
            let separate_hint = locale.tr(message_id!("meshedit-cell-separate-hint"));
            let selection_enabled = enabled && state.selected_face_count > 0;
            let segments = [
                Segment {
                    icon: Some(AppIcon::Delete),
                    label: &delete,
                    tooltip: Some(&delete_hint),
                    enabled: selection_enabled,
                    active: false,
                },
                Segment {
                    icon: Some(AppIcon::Keep),
                    label: &crop,
                    tooltip: Some(&crop_hint),
                    enabled: selection_enabled,
                    active: false,
                },
                Segment {
                    icon: Some(AppIcon::Cut),
                    label: &cut,
                    tooltip: Some(&cut_hint),
                    enabled: selection_enabled,
                    active: false,
                },
                Segment {
                    icon: Some(AppIcon::Separate),
                    label: &separate,
                    tooltip: Some(&separate_hint),
                    enabled: selection_enabled,
                    active: false,
                },
            ];
            match theme::segmented(ui, &segments) {
                Some(0) => Some(MeshEditorAction::Delete),
                Some(1) => Some(MeshEditorAction::Crop),
                Some(2) => Some(MeshEditorAction::Cut),
                Some(FOURTH_CELL) => Some(MeshEditorAction::Separate),
                _ => None,
            }
        },
    )
}

/// Close holes whose rims the marked faces hold, on visible layers.
pub(super) fn close_holes(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    theme::section(
        ui,
        locale,
        message_id!("meshedit-section-close-holes"),
        |ui| {
            let mut action = None;
            let label = locale.tr(message_id!("meshedit-cell-close-holes"));
            let hint = locale.tr(message_id!("meshedit-cell-close-holes-hint"));
            let button_width = theme::button_width(ui, Some(AppIcon::CloseHoles), &label)
                .max(CLOSE_HOLES_WIDTH_PX);
            cell_row(ui, 1, |ui, _| {
                if tool_cell(
                    ui,
                    ToolCell {
                        width: button_width,
                        icon: AppIcon::CloseHoles,
                        label: &label,
                        tooltip: &hint,
                        enabled: enabled && state.selected_face_count > 0,
                        active: false,
                    },
                )
                .clicked()
                {
                    action = Some(MeshEditorAction::CloseHoles);
                }
            });
            close_holes_limit_control(ui, scene_key, enabled, locale);
            action
        },
    )
}

fn close_holes_limit_control(
    ui: &mut egui::Ui,
    scene_key: SceneKey,
    enabled: bool,
    locale: &LocaleManager,
) {
    let mut armed = close_holes_limit_enabled(ui.ctx(), scene_key);
    let mut limit = close_holes_limit_value_mm(ui.ctx(), scene_key);
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = metrics::WINDOW_ROW_GAP_PX;
            let checkbox = ui.add_enabled(enabled, egui::Checkbox::without_text(&mut armed));
            if checkbox.has_focus() {
                ui.painter().rect_stroke(
                    checkbox.rect.shrink(1.0),
                    metrics::RADIUS_CONTROL_PX,
                    egui::Stroke::new(CHECKBOX_FOCUS_STROKE_PX, ThemeTokens::from_ui(ui).accent()),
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
            let checkbox =
                checkbox.on_hover_text(locale.tr(message_id!("meshedit-limit-checkbox-hint")));
            let _ = checkbox;
            ui.label(
                egui::RichText::new(locale.tr(message_id!("meshedit-limit-label")))
                    .size(metrics::WINDOW_SECONDARY_PX)
                    .color(ThemeTokens::from_ui(ui).text_weak()),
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
        },
    );
    set_close_holes_limit_enabled(ui.ctx(), scene_key, armed);
    set_close_holes_limit_mm(ui.ctx(), scene_key, limit);
}
