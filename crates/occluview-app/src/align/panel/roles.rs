//! The row that names which scan moves onto which.
//!
//! The pair comes from the operator's first click, or is guessed when two
//! scans are open; the row states the direction and offers a swap.

use eframe::egui;

use crate::align::align_markings::AlignSide;
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;

/// Longest scan name shown; both names and the button share one row.
const NAME_BUDGET: usize = 13;

/// The two scans of the pair, as the operator's own file names.
pub(crate) struct AlignRoles {
    /// Name of the scan that will move.
    pub(crate) moving: String,
    /// Name of the scan that stays put.
    pub(crate) fixed: String,
    /// Whether this is still the arm-time guess rather than the operator's own
    /// choice. Only the wording changes; the swap works either way.
    pub(crate) implied: bool,
}

impl AlignRoles {
    /// The sentence for the panel. Names stay raw data; only the frame
    /// words resolve through the catalog.
    pub(crate) fn sentence(&self, locale: &crate::i18n::LocaleManager) -> String {
        let moving = shorten_tail(&self.moving);
        let fixed = shorten_tail(&self.fixed);
        let key = if self.implied {
            crate::i18n::message_id!("align-pair-guessed")
        } else {
            crate::i18n::message_id!("align-pair-decided")
        };
        locale.tr_with(key, &[("moving", &moving), ("fixed", &fixed)])
    }

    /// What the row explains on hover.
    pub(crate) fn hint(&self, locale: &crate::i18n::LocaleManager) -> String {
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

    /// The compact label used by the Brush tool's explicit mesh selector.
    pub(crate) fn side_name(&self, side: AlignSide) -> String {
        match side {
            AlignSide::Moving => shorten_tail(&self.moving),
            AlignSide::Fixed => shorten_tail(&self.fixed),
        }
    }
}

/// Cut a name to the budget, keeping its end, where two scans differ.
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

pub(crate) use self::shorten_tail as shorten;

/// Draw the row. Returns whether the operator asked to turn the pair around.
pub(crate) fn show(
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
            egui::vec2(text_width, crate::align::align_panel::CHIP_HEIGHT),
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
        swap = crate::align::align_panel::chip(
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

