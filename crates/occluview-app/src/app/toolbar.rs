//! Top toolbar: file and scene controls, tool toggles, and their hotkeys.

use std::path::PathBuf;

use eframe::egui;

use super::app_recent_popup::RecentFilesAction;
use super::app_recent_popup::{recent_files_popup_id, show_recent_files_popup};
use super::information_dialog::InformationDialog;
use super::settings::popup::{settings_popup_id, show_settings_toolbar_toggle};
use super::state_tool::ViewportTool;
use super::{SceneContext, OPEN_DIALOG_EXTENSIONS};
use crate::measure::tool::{self, MeasureMode};
use crate::ui::icons::AppIcon;
use crate::ui::theme;
use crate::ui::toolbar_toggle::{toolbar_toggle, toolbar_toggle_width, ToolbarToggle};

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "One flag per toolbar control; dispatch order is fixed."
)]
struct ToolbarActions {
    toggle_cut_view: bool,
    toggle_measure: Option<MeasureMode>,
    toggle_align: bool,
    toggle_edit_mesh: bool,
    open_help: bool,
    open_file: bool,
    add_files: bool,
    clear_recent: bool,
    recent_to_open: Option<Vec<PathBuf>>,
}

impl SceneContext<'_> {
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
        // Recent-files chevron, dividers and control spacing.
        let chrome_width = 18.0 + 4.0 + 3.0 * 13.0 + 14.0 * ui.spacing().item_spacing.x;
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
    #[expect(
        clippy::too_many_lines,
        reason = "One toolbar row: each control appears once, in reading order."
    )]
    pub(super) fn show_toolbar(&mut self, root_ui: &mut egui::Ui) {
        let ctx = root_ui.ctx().clone();
        if self.ui.close_guard_open
            || self.ui.pending_replace_open.is_some()
            || self.ui.app_error.is_some()
            || self.ui.information_dialog.is_open()
        {
            egui::Popup::close_id(&ctx, settings_popup_id());
        }
        // Ctrl+O, the shortcut the Open tooltip names.
        let open_shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
        // Plain-letter toolbar hotkeys, ignored while a modal dialog is open.
        let cut_shortcut = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::C);
        let ruler_shortcut = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::M);
        let thickness_shortcut = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::T);
        let align_shortcut = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::A);
        let edit_shortcut = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::E);
        let can_switch_tools = !self.document.edit_mode.is_busy() && !self.tools.sculpt.is_busy();
        let can_cut = self.can_render_cut_view() && can_switch_tools;
        let has_pickable_layer = self.has_measurable_layer();
        let can_measure = tool::measure_menu_enabled(has_pickable_layer, !can_switch_tools);
        let can_edit_mesh = has_pickable_layer;
        let mut actions = ToolbarActions::default();
        if !self.ui.modal_dialog_open() && !ctx.egui_wants_keyboard_input() {
            let consume = |ctx: &egui::Context, shortcut: &egui::KeyboardShortcut| {
                ctx.input_mut(|input| input.consume_key(shortcut.modifiers, shortcut.logical_key))
            };
            if consume(&ctx, &cut_shortcut) && can_cut {
                actions.toggle_cut_view = true;
            }
            if consume(&ctx, &ruler_shortcut) && can_measure {
                actions.toggle_measure = Some(MeasureMode::Ruler);
            }
            if consume(&ctx, &thickness_shortcut) && can_measure {
                actions.toggle_measure = Some(MeasureMode::Thickness);
            }
            if consume(&ctx, &align_shortcut) && can_measure {
                actions.toggle_align = true;
            }
            if consume(&ctx, &edit_shortcut) && can_edit_mesh {
                actions.toggle_edit_mesh = true;
            }
        }
        if !self.ui.modal_dialog_open() && !ctx.egui_wants_keyboard_input() {
            actions.open_help =
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F1));
        }
        // Ctrl+O obeys the same modal and keyboard-focus gate as the other shortcuts.
        if !self.ui.modal_dialog_open() && !ctx.egui_wants_keyboard_input() {
            actions.open_file = ctx.input_mut(|input| input.consume_shortcut(&open_shortcut));
        }

        egui::Panel::top("toolbar")
            .exact_size(theme::TOOLBAR_HEIGHT_PX)
            .frame(
                egui::Frame::default()
                    .fill(theme::ThemeTokens::from_ui(root_ui).toolbar_fill())
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        theme::ThemeTokens::from_ui(root_ui).hairline(),
                    ))
                    .inner_margin(egui::Margin::symmetric(8, 0)),
            )
            .show(root_ui, |ui| {
                if self.ui.command_dialog_open() {
                    ui.disable();
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let compact = self.toolbar_needs_compact(ui);

                    let open_shortcut_text = ui.ctx().format_shortcut(&open_shortcut);
                    let open_hint = self.ui.locale.tr_with(
                        crate::i18n::message_id!("toolbar-open-hint"),
                        &[("shortcut", &open_shortcut_text)],
                    );
                    if toolbar_toggle(
                        ui,
                        ToolbarToggle::new(
                            AppIcon::Open,
                            &self
                                .ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-open-label")),
                            true,
                            false,
                            &open_hint,
                        )
                        .compact(compact),
                    )
                    .clicked()
                    {
                        actions.open_file = true;
                    }
                    let can_show_recent = !self.persistence.recent_files.is_empty()
                        || !self.persistence.recent_files_writable;
                    ui.add_enabled_ui(can_show_recent, |ui| {
                        let (rect, response) =
                            ui.allocate_exact_size(egui::vec2(18.0, 22.0), egui::Sense::click());
                        crate::ui::icons::paint(
                            ui.painter(),
                            rect,
                            AppIcon::ChevronDown,
                            if response.hovered() {
                                theme::ThemeTokens::from_ui(ui).text()
                            } else {
                                theme::ThemeTokens::from_ui(ui).text_weak()
                            },
                        );
                        crate::ui::accessibility::button(
                            &response,
                            &self
                                .ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-recent-hint")),
                            can_show_recent,
                            Some(egui::Popup::is_id_open(ui.ctx(), recent_files_popup_id())),
                        );
                        let response = response.on_hover_text(
                            self.ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-recent-hint")),
                        );
                        if let Some(action) = show_recent_files_popup(
                            &response,
                            &self.persistence.recent_files,
                            &self.ui.locale,
                        ) {
                            match action {
                                RecentFilesAction::Open(paths) => {
                                    actions.recent_to_open = Some(paths);
                                }
                                RecentFilesAction::Clear => actions.clear_recent = true,
                            }
                        }
                    });
                    ui.add_space(4.0);
                    if toolbar_toggle(
                        ui,
                        ToolbarToggle::new(
                            AppIcon::Add,
                            &self
                                .ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-add-label")),
                            true,
                            false,
                            &self
                                .ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-add-hint")),
                        )
                        .compact(compact),
                    )
                    .clicked()
                    {
                        actions.add_files = true;
                    }

                    toolbar_divider(ui);

                    self.show_scenes_menu(ui, compact);
                    toolbar_divider(ui);

                    let cut_shortcut_text = ui.ctx().format_shortcut(&cut_shortcut);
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
                        ToolbarToggle::new(
                            AppIcon::Cut,
                            &self
                                .ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-cut-label")),
                            can_cut,
                            self.tools.cut_view.is_active(),
                            &cut_hint,
                        )
                        .compact(compact),
                    )
                    .clicked()
                    {
                        actions.toggle_cut_view = true;
                    }

                    toolbar_divider(ui);

                    let entries = [
                        (
                            AppIcon::Ruler,
                            MeasureMode::Ruler,
                            self.ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-ruler-label")),
                            crate::i18n::message_id!("toolbar-ruler-hint"),
                            ruler_shortcut,
                        ),
                        (
                            AppIcon::Thickness,
                            MeasureMode::Thickness,
                            self.ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-thickness-label")),
                            crate::i18n::message_id!("toolbar-thickness-hint"),
                            thickness_shortcut,
                        ),
                    ];
                    for (icon, mode, label, hint_key, shortcut) in entries {
                        let shortcut_text = ui.ctx().format_shortcut(&shortcut);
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
                            ToolbarToggle::new(icon, &label, can_measure, active, &tooltip)
                                .compact(compact),
                        )
                        .clicked()
                        {
                            actions.toggle_measure = Some(mode);
                        }
                    }

                    let align_shortcut_text = ui.ctx().format_shortcut(&align_shortcut);
                    let align_hint = self.ui.locale.tr_with(
                        crate::i18n::message_id!("toolbar-align-hint"),
                        &[("shortcut", &align_shortcut_text)],
                    );
                    if toolbar_toggle(
                        ui,
                        ToolbarToggle::new(
                            AppIcon::Align,
                            &self
                                .ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-align-label")),
                            can_measure,
                            self.align_active(),
                            &align_hint,
                        )
                        .compact(compact),
                    )
                    .clicked()
                    {
                        actions.toggle_align = true;
                    }

                    let edit_active = self.document.edit_mode.has_active_session();
                    let edit_shortcut_text = ui.ctx().format_shortcut(&edit_shortcut);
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
                        ToolbarToggle::new(
                            AppIcon::EditMesh,
                            &self
                                .ui
                                .locale
                                .tr(crate::i18n::message_id!("toolbar-edit-label")),
                            can_edit_mesh,
                            edit_active,
                            &edit_hint,
                        )
                        .compact(compact),
                    )
                    .clicked()
                    {
                        actions.toggle_edit_mesh = true;
                    }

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
                });
            });

        self.apply_toolbar_actions(&ctx, actions);
    }

    /// Apply the toolbar request in the fixed order: edit, align, cut, measure,
    /// help, open, add, recent.
    fn apply_toolbar_actions(&mut self, ctx: &egui::Context, actions: ToolbarActions) {
        if actions.toggle_edit_mesh
            || actions.toggle_align
            || actions.toggle_cut_view
            || actions.toggle_measure.is_some()
        {
            *self.preserve_on_transfer_undo = true;
        }

        // Edit button and E share one entry path; a second session would discard the first's selection.
        if actions.toggle_edit_mesh {
            let can_edit_mesh = self.has_measurable_layer();
            let edit_active = self.document.edit_mode.has_active_session();
            let first_layer = self.document.scene.as_ref().and_then(|scene| {
                scene
                    .meshes()
                    .iter()
                    .find(|entry| {
                        !entry.mesh.is_point_cloud()
                            && entry.visible
                            && entry.mesh.triangle_count() > 0
                    })
                    .map(occluview_core::SceneMesh::id)
            });
            if let (false, true, Some(layer_id)) = (edit_active, can_edit_mesh, first_layer) {
                if !self.begin_mesh_edit_session(layer_id)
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
        }

        if actions.toggle_align {
            if self.align_active() {
                // Disabling Align reverts the pending alignment; Done commits it.
                self.cancel_align_session(ctx);
            } else {
                self.arm_align_tool(ctx);
            }
        }
        if actions.toggle_cut_view {
            if self.tools.cut_view.is_active() {
                self.tools.cut_view.disable();
            } else if self.prepare_viewport_tool_entry(ViewportTool::Cut, ctx) {
                self.tools.cut_view.enable();
            }
            self.render.invalidation.overlay_tools_changed();
        }
        if let Some(clicked) = actions.toggle_measure {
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

        if actions.open_help {
            self.ui.information_dialog = InformationDialog::KeyboardMouse;
        }
        if actions.open_file {
            self.open_files_dialog();
        }
        if actions.add_files {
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
        if actions.clear_recent {
            self.persistence.clear_recent_files();
        }
        if let Some(paths) = actions.recent_to_open {
            self.replace_paths(&paths, "recent");
        }
    }
}

/// Slim vertical hairline between toolbar groups.
fn toolbar_divider(ui: &mut egui::Ui) {
    theme::vertical_divider(ui, 18.0);
}
