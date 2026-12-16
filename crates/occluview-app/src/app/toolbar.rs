//! Top toolbar: file and scene controls, tool toggles, and their hotkeys.

use std::path::PathBuf;

use eframe::egui;

use super::information_dialog::InformationDialog;
use super::recent_popup::RecentFilesAction;
use super::recent_popup::{recent_files_popup_id, show_recent_files_popup};
use super::settings::popup::{settings_popup_id, show_settings_toolbar_toggle};
use super::state_tool::ViewportTool;
use super::{OPEN_DIALOG_EXTENSIONS, SceneContext};
use crate::measure::tool::{self, MeasureMode};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, ThemeTokens, metrics};
use crate::ui::toolbar_toggle::{ToolbarToggle, toolbar_toggle, toolbar_toggle_width};

/// Horizontal inner margin of the toolbar frame in points.
const TOOLBAR_HORIZONTAL_INSET: i8 = 8;

#[derive(Default)]
struct ToolbarActions {
    tools: ToolActions,
    files: FileActions,
    recent: RecentActions,
    open_help: bool,
}

#[derive(Default)]
struct ToolActions {
    cut_view: bool,
    measure: Option<MeasureMode>,
    align: bool,
    edit_mesh: bool,
}

impl ToolActions {
    fn requests_preserve_undo(&self) -> bool {
        self.edit_mesh || self.align || self.cut_view || self.measure.is_some()
    }
}

#[derive(Default)]
struct FileActions {
    open_file: bool,
    add_files: bool,
}

#[derive(Default)]
struct RecentActions {
    clear_recent: bool,
    recent_to_open: Option<Vec<PathBuf>>,
}

struct ToolbarShortcuts {
    open: egui::KeyboardShortcut,
    cut: egui::KeyboardShortcut,
    ruler: egui::KeyboardShortcut,
    thickness: egui::KeyboardShortcut,
    align: egui::KeyboardShortcut,
    edit: egui::KeyboardShortcut,
}

impl ToolbarShortcuts {
    fn new() -> Self {
        let command = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
        let plain = |key| egui::KeyboardShortcut::new(egui::Modifiers::NONE, key);
        Self {
            open: command,
            cut: plain(egui::Key::C),
            ruler: plain(egui::Key::M),
            thickness: plain(egui::Key::T),
            align: plain(egui::Key::A),
            edit: plain(egui::Key::E),
        }
    }
}

fn consume_shortcut(ctx: &egui::Context, shortcut: egui::KeyboardShortcut) -> bool {
    ctx.input_mut(|input| input.consume_key(shortcut.modifiers, shortcut.logical_key))
}

impl SceneContext<'_> {
    fn can_switch_tools(&self) -> bool {
        !self.document.edit_mode.is_busy() && !self.tools.sculpt.is_busy()
    }

    fn toolbar_needs_compact(&self, ui: &egui::Ui) -> bool {
        let controls = [
            (crate::i18n::message_id!("toolbar-open-label"), false),
            (crate::i18n::message_id!("toolbar-add-label"), false),
            (
                crate::i18n::message_id!("toolbar-cut-label"),
                self.tools.cut_view.is_active(),
            ),
            (
                crate::i18n::message_id!("toolbar-ruler-label"),
                self.tools.measure.mode() == Some(MeasureMode::Ruler),
            ),
            (
                crate::i18n::message_id!("toolbar-thickness-label"),
                self.tools.measure.mode() == Some(MeasureMode::Thickness),
            ),
            (
                crate::i18n::message_id!("toolbar-align-label"),
                self.align_active(),
            ),
            (
                crate::i18n::message_id!("toolbar-edit-label"),
                self.document.edit_mode.has_active_session(),
            ),
            (
                crate::i18n::message_id!("toolbar-settings-label"),
                egui::Popup::is_id_open(ui.ctx(), settings_popup_id()),
            ),
        ];
        let controls_width: f32 = controls
            .iter()
            .map(|(key, active)| toolbar_toggle_width(ui, &self.ui.locale.tr(*key), *active))
            .sum();
        let chrome_width = metrics::TOOLBAR_CHEVRON_WIDTH_PX
            + metrics::TOOLBAR_CONTROL_GAP_PX
            + metrics::TOOLBAR_DIVIDER_COUNT * metrics::TOOLBAR_DIVIDER_WIDTH_PX
            + metrics::TOOLBAR_SPACING_SLOTS * ui.spacing().item_spacing.x;
        let scenes_width = toolbar_toggle_width(
            ui,
            &self
                .ui
                .locale
                .tr(crate::i18n::message_id!("workspace-scenes")),
            false,
        );
        controls_width + scenes_width + chrome_width > ui.available_width()
    }

    /// Draw the top toolbar and dispatch its actions after layout.
    pub(super) fn show_toolbar(&mut self, root_ui: &mut egui::Ui) {
        let ctx = root_ui.ctx().clone();
        if self.ui.close_guard_open
            || self.ui.pending_replace_open.is_some()
            || self.ui.app_error.is_some()
            || self.ui.information_dialog.is_open()
        {
            egui::Popup::close_id(&ctx, settings_popup_id());
        }
        let shortcuts = ToolbarShortcuts::new();
        let mut actions = ToolbarActions::default();
        let shortcuts_enabled = !self.ui.modal_dialog_open() && !ctx.egui_wants_keyboard_input();
        if shortcuts_enabled {
            self.collect_toolbar_shortcuts(&ctx, &shortcuts, &mut actions);
        }
        self.show_toolbar_panel(root_ui, &shortcuts, &mut actions);
        self.apply_toolbar_actions(&ctx, actions);
    }

    fn collect_toolbar_shortcuts(
        &mut self,
        ctx: &egui::Context,
        shortcuts: &ToolbarShortcuts,
        actions: &mut ToolbarActions,
    ) {
        let can_switch_tools = self.can_switch_tools();
        let can_cut = self.can_render_cut_view() && can_switch_tools;
        let has_pickable_layer = self.has_measurable_layer();
        let can_measure = tool::measure_menu_enabled(has_pickable_layer, !can_switch_tools);
        let can_edit_mesh = has_pickable_layer;
        if consume_shortcut(ctx, shortcuts.cut) && can_cut {
            actions.tools.cut_view = true;
        }
        if consume_shortcut(ctx, shortcuts.ruler) && can_measure {
            actions.tools.measure = Some(MeasureMode::Ruler);
        }
        if consume_shortcut(ctx, shortcuts.thickness) && can_measure {
            actions.tools.measure = Some(MeasureMode::Thickness);
        }
        if consume_shortcut(ctx, shortcuts.align) && can_measure {
            actions.tools.align = true;
        }
        if consume_shortcut(ctx, shortcuts.edit) && can_edit_mesh {
            actions.tools.edit_mesh = true;
        }
        actions.open_help =
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F1));
        // Ctrl+O obeys the same modal and keyboard-focus gate as the other shortcuts.
        actions.files.open_file = ctx.input_mut(|input| input.consume_shortcut(&shortcuts.open));
    }

    fn show_toolbar_panel(
        &mut self,
        root_ui: &mut egui::Ui,
        shortcuts: &ToolbarShortcuts,
        actions: &mut ToolbarActions,
    ) {
        let tokens = ThemeTokens::from_ui(root_ui);
        egui::Panel::top("toolbar")
            .exact_size(theme::TOOLBAR_HEIGHT_PX)
            .frame(
                egui::Frame::default()
                    .fill(tokens.toolbar_fill())
                    .stroke(egui::Stroke::new(1.0_f32, tokens.hairline()))
                    .inner_margin(egui::Margin::symmetric(TOOLBAR_HORIZONTAL_INSET, 0)),
            )
            .show(root_ui, |ui| {
                if self.ui.command_dialog_open() {
                    ui.disable();
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = metrics::TOOLBAR_ITEM_SPACING_PX;
                    let compact = self.toolbar_needs_compact(ui);
                    self.show_toolbar_file_group(ui, compact, shortcuts, actions);
                    toolbar_divider(ui);
                    self.show_scenes_menu(ui, compact);
                    toolbar_divider(ui);
                    self.show_cut_toggle(ui, compact, shortcuts, actions);
                    toolbar_divider(ui);
                    self.show_measure_toggles(ui, compact, shortcuts, actions);
                    self.show_align_and_edit_toggles(ui, compact, shortcuts, actions);
                    self.show_settings_group(ui, compact);
                });
            });
    }

    fn show_toolbar_file_group(
        &mut self,
        ui: &mut egui::Ui,
        compact: bool,
        shortcuts: &ToolbarShortcuts,
        actions: &mut ToolbarActions,
    ) {
        let tokens = ThemeTokens::from_ui(ui);
        let open_label = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("toolbar-open-label"));
        let open_shortcut_text = ui.ctx().format_shortcut(&shortcuts.open);
        let open_hint = self.ui.locale.tr_with(
            crate::i18n::message_id!("toolbar-open-hint"),
            &[("shortcut", &open_shortcut_text)],
        );
        if toolbar_toggle(
            ui,
            ToolbarToggle::button(AppIcon::Open, &open_label, &open_hint).compact(compact),
        )
        .clicked()
        {
            actions.files.open_file = true;
        }
        self.show_recent_files_control(ui, tokens, actions);
        ui.add_space(metrics::TOOLBAR_CONTROL_GAP_PX);
        let add_label = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("toolbar-add-label"));
        let add_hint = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("toolbar-add-hint"));
        if toolbar_toggle(
            ui,
            ToolbarToggle::button(AppIcon::Add, &add_label, &add_hint).compact(compact),
        )
        .clicked()
        {
            actions.files.add_files = true;
        }
    }

    fn show_recent_files_control(
        &mut self,
        ui: &mut egui::Ui,
        tokens: ThemeTokens,
        actions: &mut ToolbarActions,
    ) {
        let can_show_recent =
            !self.persistence.recent_files.is_empty() || !self.persistence.recent_files_writable;
        ui.add_enabled_ui(can_show_recent, |ui| {
            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(
                    metrics::TOOLBAR_CHEVRON_WIDTH_PX,
                    metrics::TOOLBAR_CHEVRON_HEIGHT_PX,
                ),
                egui::Sense::click(),
            );
            crate::ui::icons::paint(
                ui.painter(),
                rect,
                AppIcon::ChevronDown,
                if response.hovered() {
                    tokens.text()
                } else {
                    tokens.text_weak()
                },
            );
            let recent_hint = self
                .ui
                .locale
                .tr(crate::i18n::message_id!("toolbar-recent-hint"));
            crate::ui::accessibility::button(
                &response,
                &recent_hint,
                can_show_recent,
                Some(egui::Popup::is_id_open(ui.ctx(), recent_files_popup_id())),
            );
            let response = response.on_hover_text(recent_hint);
            if let Some(action) =
                show_recent_files_popup(&response, &self.persistence.recent_files, &self.ui.locale)
            {
                match action {
                    RecentFilesAction::Open(paths) => {
                        actions.recent.recent_to_open = Some(paths);
                    }
                    RecentFilesAction::Clear => actions.recent.clear_recent = true,
                }
            }
        });
    }

    fn show_cut_toggle(
        &mut self,
        ui: &mut egui::Ui,
        compact: bool,
        shortcuts: &ToolbarShortcuts,
        actions: &mut ToolbarActions,
    ) {
        let can_switch_tools = self.can_switch_tools();
        let can_cut = self.can_render_cut_view() && can_switch_tools;
        let cut_label = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("toolbar-cut-label"));
        let cut_shortcut_text = ui.ctx().format_shortcut(&shortcuts.cut);
        let cut_hint = if can_cut {
            self.ui.locale.tr_with(
                crate::i18n::message_id!("toolbar-cut-hint"),
                &[("shortcut", &cut_shortcut_text)],
            )
        } else {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("toolbar-cut-unavailable"))
        };
        if toolbar_toggle(
            ui,
            ToolbarToggle::button(AppIcon::Cut, &cut_label, &cut_hint)
                .enabled(can_cut)
                .active(self.tools.cut_view.is_active())
                .compact(compact),
        )
        .clicked()
        {
            actions.tools.cut_view = true;
        }
    }

    fn show_measure_toggles(
        &mut self,
        ui: &mut egui::Ui,
        compact: bool,
        shortcuts: &ToolbarShortcuts,
        actions: &mut ToolbarActions,
    ) {
        let can_switch_tools = self.can_switch_tools();
        let has_pickable_layer = self.has_measurable_layer();
        let can_measure = tool::measure_menu_enabled(has_pickable_layer, !can_switch_tools);
        let entries = [
            (
                AppIcon::Ruler,
                MeasureMode::Ruler,
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("toolbar-ruler-label")),
                crate::i18n::message_id!("toolbar-ruler-hint"),
                &shortcuts.ruler,
            ),
            (
                AppIcon::Thickness,
                MeasureMode::Thickness,
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("toolbar-thickness-label")),
                crate::i18n::message_id!("toolbar-thickness-hint"),
                &shortcuts.thickness,
            ),
        ];
        for (icon, mode, label, hint_key, shortcut) in entries {
            let shortcut_text = ui.ctx().format_shortcut(shortcut);
            let tooltip = if !can_switch_tools {
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("repair-edit-busy"))
            } else if !has_pickable_layer {
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("toolbar-measure-needs-layer"))
            } else {
                self.ui
                    .locale
                    .tr_with(hint_key, &[("shortcut", &shortcut_text)])
            };
            let active = self.tools.measure.mode() == Some(mode);
            if toolbar_toggle(
                ui,
                ToolbarToggle::button(icon, &label, &tooltip)
                    .enabled(can_measure)
                    .active(active)
                    .compact(compact),
            )
            .clicked()
            {
                actions.tools.measure = Some(mode);
            }
        }
    }

    fn show_align_and_edit_toggles(
        &mut self,
        ui: &mut egui::Ui,
        compact: bool,
        shortcuts: &ToolbarShortcuts,
        actions: &mut ToolbarActions,
    ) {
        let can_switch_tools = self.can_switch_tools();
        let has_pickable_layer = self.has_measurable_layer();
        let can_measure = tool::measure_menu_enabled(has_pickable_layer, !can_switch_tools);
        let align_label = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("toolbar-align-label"));
        let align_shortcut_text = ui.ctx().format_shortcut(&shortcuts.align);
        let align_hint = self.ui.locale.tr_with(
            crate::i18n::message_id!("toolbar-align-hint"),
            &[("shortcut", &align_shortcut_text)],
        );
        if toolbar_toggle(
            ui,
            ToolbarToggle::button(AppIcon::Align, &align_label, &align_hint)
                .enabled(can_measure)
                .active(self.align_active())
                .compact(compact),
        )
        .clicked()
        {
            actions.tools.align = true;
        }

        let can_edit_mesh = has_pickable_layer;
        let edit_active = self.document.edit_mode.has_active_session();
        let edit_label = self
            .ui
            .locale
            .tr(crate::i18n::message_id!("toolbar-edit-label"));
        let edit_shortcut_text = ui.ctx().format_shortcut(&shortcuts.edit);
        let edit_hint = if edit_active {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("toolbar-edit-open"))
        } else {
            self.ui.locale.tr_with(
                crate::i18n::message_id!("toolbar-edit-hint"),
                &[("shortcut", &edit_shortcut_text)],
            )
        };
        if toolbar_toggle(
            ui,
            ToolbarToggle::button(AppIcon::EditMesh, &edit_label, &edit_hint)
                .enabled(can_edit_mesh)
                .active(edit_active)
                .compact(compact),
        )
        .clicked()
        {
            actions.tools.edit_mesh = true;
        }
    }

    fn show_settings_group(&mut self, ui: &mut egui::Ui, compact: bool) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let response = show_settings_toolbar_toggle(
                ui,
                !self.ui.close_guard_open,
                &self.ui.locale,
                compact,
            );
            if response.clicked() {
                self.ui.information_dialog = InformationDialog::None;
            }
            self.show_settings_popup(&response);
        });
    }

    /// Apply the toolbar request in the fixed order: edit, align, cut, measure,
    /// help, open, add, recent.
    fn apply_toolbar_actions(&mut self, ctx: &egui::Context, actions: ToolbarActions) {
        if actions.tools.requests_preserve_undo() {
            *self.preserve_on_transfer_undo = true;
        }
        if actions.tools.edit_mesh {
            self.apply_edit_mesh_toggle();
        }
        if actions.tools.align {
            if self.align_active() {
                // Disabling Align reverts the pending alignment; Done commits it.
                self.cancel_align_session(ctx);
            } else {
                self.arm_align_tool(ctx);
            }
        }
        if actions.tools.cut_view {
            self.apply_cut_toggle(ctx);
        }
        if let Some(clicked) = actions.tools.measure {
            self.apply_measure_toggle(clicked, ctx);
        }
        if actions.open_help {
            self.ui.information_dialog = InformationDialog::KeyboardMouse;
        }
        self.apply_file_actions(actions.files, actions.recent);
    }

    fn apply_edit_mesh_toggle(&mut self) {
        // Edit button and E share one entry path; a second session would discard the
        // first's selection.
        let can_edit_mesh = self.has_measurable_layer();
        let edit_active = self.document.edit_mode.has_active_session();
        let first_layer = self.document.scene.as_ref().and_then(|scene| {
            scene
                .meshes()
                .iter()
                .find(|entry| {
                    !entry.mesh.is_point_cloud() && entry.visible && entry.mesh.triangle_count() > 0
                })
                .map(occluview_core::SceneMesh::id)
        });
        if let (false, true, Some(layer_id)) = (edit_active, can_edit_mesh, first_layer)
            && !self.begin_mesh_edit_session(layer_id)
            && matches!(
                self.document.edit_mode.take_session_start_failure(),
                Some(crate::edit_mode::EditSessionStartFailure::HistoryCapacityUnavailable)
            )
        {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("workspace-history-budget")),
            );
        }
    }

    fn apply_cut_toggle(&mut self, ctx: &egui::Context) {
        if self.tools.cut_view.is_active() {
            self.tools.cut_view.disable();
        } else if self.prepare_viewport_tool_entry(ViewportTool::Cut, ctx) {
            self.tools.cut_view.enable();
        }
        self.render.invalidation.overlay_tools_changed();
    }

    fn apply_measure_toggle(&mut self, clicked: MeasureMode, ctx: &egui::Context) {
        let (next, disable_cut) = tool::apply_menu_toggle(
            self.tools.measure.mode(),
            self.tools.cut_view.is_active(),
            clicked,
        );
        if disable_cut {
            self.tools.cut_view.disable();
            self.render.invalidation.overlay_tools_changed();
        }
        match next {
            Some(mode) => {
                if self.prepare_viewport_tool_entry(ViewportTool::Measure, ctx) {
                    self.tools.measure.arm(mode);
                }
            }
            None => self.tools.measure.disarm(),
        }
        ctx.request_repaint();
    }

    fn apply_file_actions(&mut self, files: FileActions, recent: RecentActions) {
        if files.open_file {
            self.open_files_dialog();
        }
        if files.add_files {
            let filter = self
                .ui
                .locale
                .tr(crate::i18n::message_id!("dialog-filter-3d-files"));
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter(&filter, OPEN_DIALOG_EXTENSIONS)
                .pick_files()
            {
                self.append_paths(&paths, "add");
            }
        }
        if recent.clear_recent {
            self.persistence.clear_recent_files();
        }
        if let Some(paths) = recent.recent_to_open {
            self.replace_paths(&paths, "recent");
        }
    }
}

/// Slim vertical hairline between toolbar groups.
fn toolbar_divider(ui: &mut egui::Ui) {
    theme::vertical_divider(ui, metrics::TOOLBAR_DIVIDER_HEIGHT_PX);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tool_requests_require_undo_preservation() {
        let actions = ToolbarActions::default();
        assert!(!actions.tools.requests_preserve_undo());

        let mut actions = ToolbarActions::default();
        actions.tools.measure = Some(MeasureMode::Ruler);
        assert!(actions.tools.requests_preserve_undo());

        let mut actions = ToolbarActions::default();
        actions.files.add_files = true;
        assert!(!actions.tools.requests_preserve_undo());
    }

    #[test]
    fn toolbar_shortcuts_keep_their_required_modifiers() {
        let shortcuts = ToolbarShortcuts::new();
        assert_eq!(shortcuts.open.modifiers, egui::Modifiers::COMMAND);
        assert_eq!(shortcuts.cut.modifiers, egui::Modifiers::NONE);
        assert_eq!(shortcuts.cut.logical_key, egui::Key::C);
    }
}
