//! Keyboard and pointer reference dialog and the hint-context selection for the status line.

use eframe::egui;

use crate::i18n::LocaleManager;
use crate::mesh_editor::overlay::EditorTab;
use crate::ui::interaction_hints::{HintContext, ALL_SECTIONS};
use crate::ui::modal_surface::show_information_modal;
use crate::ui::theme;

use super::information_dialog::InformationDialog;
use super::SceneContext;

const HELP_ROW_HEIGHT: f32 = 22.0;

const HELP_GESTURE_WIDTH: f32 = 172.0;

enum HelpAction {
    Gesture(&'static str),
    Message(crate::i18n::MessageId),
}

const HELP_ROWS: &[(&str, HelpAction)] = &[
    ("Ctrl+O", HelpAction::Gesture("Ctrl+O")),
    ("RMB drag", HelpAction::Gesture("RMB drag")),
    ("MMB drag", HelpAction::Gesture("MMB drag")),
    ("Wheel / pinch", HelpAction::Gesture("Wheel")),
    ("MMB click", HelpAction::Gesture("MMB click")),
    (
        "E / A / C",
        HelpAction::Message(crate::i18n::message_id!("help-basic-tools")),
    ),
    ("Ctrl+Z", HelpAction::Gesture("Ctrl+Z")),
    (
        "Ctrl+Y / Ctrl+Shift+Z",
        HelpAction::Gesture("Ctrl+Y / Ctrl+Shift+Z"),
    ),
    ("Delete", HelpAction::Gesture("Delete / Backspace")),
    (
        "1 / 2",
        HelpAction::Message(crate::i18n::message_id!("help-basic-sculpt")),
    ),
    ("F6 / Shift+F6", HelpAction::Gesture("F6 / Shift+F6")),
    (
        "MMB: scene tab",
        HelpAction::Message(crate::i18n::message_id!("help-basic-close-scene")),
    ),
];

impl SceneContext<'_> {
    pub(super) fn show_help_dialog(&mut self, ctx: &egui::Context) {
        if self.ui.information_dialog != InformationDialog::KeyboardMouse {
            return;
        }

        let mut close = false;
        let close_label = self.ui.locale.tr(crate::i18n::message_id!("help-close"));
        let modal_response = show_information_modal(
            ctx,
            egui::Id::new("occluview-keyboard-mouse-dialog-v1"),
            egui::vec2(620.0, 370.0),
            &close_label,
            |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(
                            self.ui.locale.tr(crate::i18n::message_id!("help-title")),
                        )
                        .strong()
                        .size(18.0)
                        .color(theme::ThemeTokens::from_context(ctx).text()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(&close_label).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);
                draw_help_rows(
                    ui,
                    &self.ui.locale,
                    self.persistence.settings.scroll_behavior,
                );
            },
        );

        if close || modal_response.should_close() {
            self.ui.information_dialog = InformationDialog::None;
        }
    }

    pub(super) fn interaction_hint_context(&self) -> HintContext {
        if self.tools.measure.is_active() {
            HintContext::Measure
        } else if self.tools.cut_view.is_active() || self.tools.bridge_split_active() {
            HintContext::Cut
        } else if self.align_active() {
            HintContext::Align
        } else if self.document.edit_mode.has_active_session() {
            match self.tools.editor_tab {
                EditorTab::EditMesh => HintContext::MeshEditing,
                EditorTab::Sculpt => HintContext::Sculpt,
            }
        } else if self.tools.contacts.is_open() {
            // An open reading replaces the navigation hint.
            HintContext::Contacts
        } else {
            HintContext::Navigation
        }
    }
}

fn draw_help_rows(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    scroll_behavior: crate::app_settings::ScrollBehavior,
) {
    let catalogue = |gesture: &str| {
        ALL_SECTIONS
            .iter()
            .flat_map(|section| section.rows)
            .find(|row| row.gesture == gesture)
            .map(|row| locale.tr(row.action_key(scroll_behavior)))
    };
    let row_height = ((ui.ctx().content_rect().height() - 110.0)
        / f32::from(u16::try_from(HELP_ROWS.len()).unwrap_or(u16::MAX))
        - 3.0)
        .clamp(18.0, HELP_ROW_HEIGHT);
    for (label, action) in HELP_ROWS {
        let action = match action {
            HelpAction::Gesture(gesture) => catalogue(gesture).unwrap_or_default(),
            HelpAction::Message(id) => locale.tr(*id),
        };
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), row_height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add_sized(
                    egui::vec2(HELP_GESTURE_WIDTH, row_height),
                    egui::Label::new(
                        egui::RichText::new(crate::i18n::platform_shortcut_text(label))
                            .strong()
                            .size(11.5)
                            .color(theme::ThemeTokens::from_ui(ui).text()),
                    )
                    .truncate(),
                );
                ui.add_space(10.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(action)
                            .size(12.0)
                            .color(theme::ThemeTokens::from_ui(ui).text_weak()),
                    )
                    .wrap(),
                );
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{HelpAction, HELP_ROWS};
    use crate::ui::interaction_hints::ALL_SECTIONS;

    #[test]
    fn help_gesture_rows_resolve_in_the_hint_catalog() {
        for (label, action) in HELP_ROWS {
            if let HelpAction::Gesture(gesture) = action {
                assert!(
                    ALL_SECTIONS
                        .iter()
                        .flat_map(|section| section.rows)
                        .any(|row| row.gesture == *gesture),
                    "help row {label} refers to a gesture missing from ALL_SECTIONS"
                );
            }
        }
    }
}
