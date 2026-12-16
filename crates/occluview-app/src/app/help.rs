//! Keyboard and pointer reference dialog and the hint-context selection for the status line.

use eframe::egui;

use crate::i18n::LocaleManager;
use crate::mesh_editor::overlay::EditorTab;
use crate::ui::interaction_hints::{ALL_SECTIONS, HintContext};
use crate::ui::modal_surface::show_information_modal;
use crate::ui::theme;

use super::SceneContext;
use super::information_dialog::InformationDialog;

const HELP_ROW_HEIGHT: f32 = 22.0;

const HELP_GESTURE_WIDTH: f32 = 172.0;

/// Preferred help dialog width in points.
const HELP_DIALOG_WIDTH: f32 = 620.0;
/// Preferred help dialog height in points.
const HELP_DIALOG_HEIGHT: f32 = 370.0;
/// Vertical spacing between help dialog items in points.
const HELP_ITEM_SPACING_Y: f32 = 3.0;
/// Title font size in the help dialog in points.
const HELP_TITLE_FONT_SIZE: f32 = 18.0;
/// Vertical gap around the help dialog separator in points.
const HELP_HEADER_SPACING: f32 = 6.0;
/// Vertical space reserved for the help dialog header in points.
const HELP_HEADER_HEIGHT_RESERVE: f32 = 110.0;
/// Row gap subtracted from the available help dialog height in points.
const HELP_ROW_GAP: f32 = 3.0;
/// Minimum help row height in points.
const HELP_ROW_MIN_HEIGHT: f32 = 18.0;
/// Font size of help row labels in points.
const HELP_LABEL_FONT_SIZE: f32 = 11.5;
/// Horizontal gap between help row columns in points.
const HELP_COLUMN_GAP: f32 = 10.0;
/// Font size of help row actions in points.
const HELP_ACTION_FONT_SIZE: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
enum HelpAction {
    Gesture(&'static str),
    Message(crate::i18n::MessageId),
}

#[derive(Clone, Copy, Debug)]
enum HelpLabel {
    Shortcut(&'static str),
    Catalog(crate::i18n::MessageId),
}

#[derive(Clone, Copy, Debug)]
struct HelpRow {
    label: HelpLabel,
    action: HelpAction,
}

impl HelpRow {
    const fn shortcut(label: &'static str, gesture: &'static str) -> Self {
        Self {
            label: HelpLabel::Shortcut(label),
            action: HelpAction::Gesture(gesture),
        }
    }

    const fn catalog(label: crate::i18n::MessageId, gesture: &'static str) -> Self {
        Self {
            label: HelpLabel::Catalog(label),
            action: HelpAction::Gesture(gesture),
        }
    }

    const fn message(label: &'static str, id: crate::i18n::MessageId) -> Self {
        Self {
            label: HelpLabel::Shortcut(label),
            action: HelpAction::Message(id),
        }
    }

    const fn catalog_message(label: crate::i18n::MessageId, id: crate::i18n::MessageId) -> Self {
        Self {
            label: HelpLabel::Catalog(label),
            action: HelpAction::Message(id),
        }
    }
}

const HELP_ROWS: &[HelpRow] = &[
    HelpRow::catalog(crate::i18n::message_id!("help-gesture-open"), "Ctrl+O"),
    HelpRow::catalog(
        crate::i18n::message_id!("help-gesture-rmb-drag"),
        "RMB drag",
    ),
    HelpRow::catalog(
        crate::i18n::message_id!("help-gesture-mmb-drag"),
        "MMB drag",
    ),
    HelpRow::catalog(
        crate::i18n::message_id!("help-gesture-wheel-pinch"),
        "Wheel",
    ),
    HelpRow::catalog(
        crate::i18n::message_id!("help-gesture-mmb-click"),
        "MMB click",
    ),
    HelpRow::message("E / A / C", crate::i18n::message_id!("help-basic-tools")),
    HelpRow::catalog(crate::i18n::message_id!("help-gesture-undo"), "Ctrl+Z"),
    HelpRow::catalog(
        crate::i18n::message_id!("help-gesture-redo"),
        "Ctrl+Y / Ctrl+Shift+Z",
    ),
    HelpRow::catalog(
        crate::i18n::message_id!("help-gesture-delete"),
        "Delete / Backspace",
    ),
    HelpRow::message("1 / 2", crate::i18n::message_id!("help-basic-sculpt")),
    HelpRow::shortcut("F6 / Shift+F6", "F6 / Shift+F6"),
    HelpRow::catalog_message(
        crate::i18n::message_id!("help-gesture-mmb-scene-tab"),
        crate::i18n::message_id!("help-basic-close-scene"),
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
            egui::vec2(HELP_DIALOG_WIDTH, HELP_DIALOG_HEIGHT),
            &close_label,
            |ui| {
                ui.spacing_mut().item_spacing.y = HELP_ITEM_SPACING_Y;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(
                            self.ui.locale.tr(crate::i18n::message_id!("help-title")),
                        )
                        .strong()
                        .size(HELP_TITLE_FONT_SIZE)
                        .color(theme::ThemeTokens::from_context(ctx).text()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(&close_label).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(HELP_HEADER_SPACING);
                ui.separator();
                ui.add_space(HELP_HEADER_SPACING);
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
    scroll_behavior: crate::settings::ScrollBehavior,
) {
    let catalogue = |gesture: &str| {
        ALL_SECTIONS
            .iter()
            .flat_map(|section| section.rows)
            .find(|row| row.gesture == gesture)
            .map(|row| locale.tr(row.action_key(scroll_behavior)))
    };
    let row_height = ((ui.ctx().content_rect().height() - HELP_HEADER_HEIGHT_RESERVE)
        / f32::from(u16::try_from(HELP_ROWS.len()).unwrap_or(u16::MAX))
        - HELP_ROW_GAP)
        .clamp(HELP_ROW_MIN_HEIGHT, HELP_ROW_HEIGHT);
    for row in HELP_ROWS {
        let action = match row.action {
            HelpAction::Gesture(gesture) => catalogue(gesture).unwrap_or_default(),
            HelpAction::Message(id) => locale.tr(id),
        };
        let label = match row.label {
            HelpLabel::Shortcut(label) => crate::i18n::platform_shortcut_text(label),
            HelpLabel::Catalog(id) => locale.tr(id),
        };
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), row_height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add_sized(
                    egui::vec2(HELP_GESTURE_WIDTH, row_height),
                    egui::Label::new(
                        egui::RichText::new(label)
                            .strong()
                            .size(HELP_LABEL_FONT_SIZE)
                            .color(theme::ThemeTokens::from_ui(ui).text()),
                    )
                    .truncate(),
                );
                ui.add_space(HELP_COLUMN_GAP);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(action)
                            .size(HELP_ACTION_FONT_SIZE)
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
    use super::{HELP_ROWS, HelpAction, HelpLabel};
    use crate::ui::interaction_hints::ALL_SECTIONS;

    #[test]
    fn help_gesture_rows_resolve_in_the_hint_catalog() {
        for row in HELP_ROWS {
            if let HelpAction::Gesture(gesture) = row.action {
                assert!(
                    ALL_SECTIONS
                        .iter()
                        .flat_map(|section| section.rows)
                        .any(|row| row.gesture == gesture),
                    "help row {:?} refers to a gesture missing from ALL_SECTIONS",
                    row.label
                );
            }
        }
    }

    #[test]
    fn gesture_labels_render_from_the_active_catalog() {
        let locale = crate::i18n::LocaleManager::for_tests_in(&["ru"]);
        assert_eq!(
            locale.tr(crate::i18n::message_id!("help-gesture-mmb-drag")),
            "СКМ перетаскивание"
        );
        assert_eq!(
            locale.tr(crate::i18n::message_id!("help-gesture-wheel-pinch")),
            "Колесо / сведение"
        );
        assert_eq!(
            locale.tr(crate::i18n::message_id!("help-gesture-delete")),
            "Del"
        );
        let german = crate::i18n::LocaleManager::for_tests_in(&["de"]);
        assert_eq!(
            german.tr(crate::i18n::message_id!("help-gesture-delete")),
            "Entf"
        );
        for row in HELP_ROWS {
            if let HelpLabel::Catalog(id) = row.label {
                let label = locale.tr(id);
                assert!(!label.is_empty());
                assert!(!label.contains("drag") && !label.contains("click"));
            }
        }
    }
}
