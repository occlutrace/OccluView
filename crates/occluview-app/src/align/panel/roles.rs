//! The row that names which scan moves onto which.

use eframe::egui;

use crate::align::markings::AlignSide;
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;

/// Characters kept from a scan name, ellipsis included.
const NAME_BUDGET: usize = 13;

/// Scan names for the role row and whether the operator chose them.
#[derive(Clone)]
pub(crate) struct AlignRoles {
    pub(crate) moving: String,
    pub(crate) fixed: String,
    /// Guessed from scene order rather than chosen by the operator.
    pub(crate) implied: bool,
}

impl AlignRoles {
    /// One line naming the moving and fixed scan, with names shortened for the row.
    fn sentence(&self, locale: &crate::i18n::LocaleManager) -> String {
        let moving = shorten_tail(&self.moving);
        let fixed = shorten_tail(&self.fixed);
        let key = if self.implied {
            crate::i18n::message_id!("align-pair-guessed")
        } else {
            crate::i18n::message_id!("align-pair-decided")
        };
        locale.tr_with(key, &[("moving", &moving), ("fixed", &fixed)])
    }

    /// Hover text with both full names and how the roles were decided.
    fn hint(&self, locale: &crate::i18n::LocaleManager) -> String {
        let key = if self.implied {
            crate::i18n::message_id!("align-pair-hint-guessed")
        } else {
            crate::i18n::message_id!("align-pair-hint-decided")
        };
        locale.tr_with(
            key,
            &[("moving", self.moving.trim()), ("fixed", self.fixed.trim())],
        )
    }

    /// Shortened name of one side, for labels that name the mesh.
    pub(crate) fn side_name(&self, side: AlignSide) -> String {
        match side {
            AlignSide::Moving => shorten_tail(&self.moving),
            AlignSide::Fixed => shorten_tail(&self.fixed),
        }
    }
}

/// Cut to the budget, keeping the tail where scan names differ.
pub(crate) fn shorten_tail(name: &str) -> String {
    let name = name.trim();
    let characters: Vec<char> = name.chars().collect();
    if characters.len() <= NAME_BUDGET {
        return name.to_owned();
    }
    let tail: String = characters[characters.len() - (NAME_BUDGET - 1)..]
        .iter()
        .collect();
    format!("…{tail}")
}

/// Draw the row; returns whether the operator asked to swap.
pub(super) fn show(
    ui: &mut egui::Ui,
    roles: Option<&AlignRoles>,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> bool {
    let Some(roles) = roles else {
        return false;
    };
    let mut swap = false;
    ui.horizontal(|ui| {
        let button_width = 62.0;
        let text_width =
            (ui.available_width() - button_width - ui.spacing().item_spacing.x).max(0.0);
        ui.allocate_ui(
            egui::vec2(text_width, crate::ui::chip::CHIP_HEIGHT),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(roles.sentence(locale))
                            .size(11.5)
                            .color(if roles.implied {
                                ui_theme::ThemeTokens::from_ui(ui).text_muted()
                            } else {
                                ui_theme::ThemeTokens::from_ui(ui).text()
                            }),
                    )
                    .on_hover_text(roles.hint(locale));
                });
            },
        );
        swap = crate::ui::chip::chip(
            ui,
            button_width,
            Some(AppIcon::Redo),
            &locale.tr(crate::i18n::message_id!("align-pair-swap")),
            enabled,
            false,
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-pair-swap-hint")))
        .clicked();
    });
    ui.add_space(2.0);
    swap
}

#[cfg(test)]
#[path = "roles_tests.rs"]
mod tests;
