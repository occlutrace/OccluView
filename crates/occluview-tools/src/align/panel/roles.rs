//! The row that names which scan moves onto which.

use eframe::egui;

use crate::align::markings::AlignSide;
use crate::ui::icons::AppIcon;
use crate::ui::text_fit::shorten_tail;
use crate::ui::theme;

/// Width of the swap-roles button, in points.
const SWAP_BUTTON_WIDTH_PX: f32 = 62.0;

/// Display names of the moving and fixed scans and how they were chosen.
#[derive(Clone)]
pub struct AlignRoles {
    /// Display name of the moving scan.
    pub moving: String,
    /// Display name of the fixed scan.
    pub fixed: String,
    /// Whether the roles were inferred rather than chosen.
    pub implied: bool,
}

impl AlignRoles {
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

    /// Display name of the scan on `side`.
    pub fn side_name(&self, side: AlignSide) -> String {
        match side {
            AlignSide::Moving => shorten_tail(&self.moving),
            AlignSide::Fixed => shorten_tail(&self.fixed),
        }
    }
}

/// Show the role row; returns whether the operator asked to swap roles.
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
        let button_width = SWAP_BUTTON_WIDTH_PX;
        let text_width =
            (ui.available_width() - button_width - ui.spacing().item_spacing.x).max(0.0);
        ui.allocate_ui(egui::vec2(text_width, crate::ui::chip::CHIP_HEIGHT), |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(roles.sentence(locale))
                        .size(theme::metrics::FONT_BODY_PX)
                        .color(if roles.implied {
                            theme::ThemeTokens::from_ui(ui).text_muted()
                        } else {
                            theme::ThemeTokens::from_ui(ui).text()
                        }),
                )
                .on_hover_text(roles.hint(locale));
            });
        });
        swap = crate::ui::chip::chip(
            ui,
            button_width,
            Some(AppIcon::Redo),
            &locale.tr(crate::i18n::message_id!("align-pair-swap")),
            crate::ui::chip::ChipState::new(enabled, false),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-pair-swap-hint")))
        .clicked();
    });
    ui.add_space(2.0);
    swap
}

#[cfg(test)]
mod tests;
