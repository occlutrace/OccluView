//! The row that names which scan moves onto which.

use eframe::egui;

use crate::align::markings::AlignSide;
use crate::ui::icons::AppIcon;
use crate::ui::text_fit::shorten_tail;
use crate::ui::theme::{self, metrics};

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
    let label = locale.tr(crate::i18n::message_id!("align-pair-swap"));
    let button_width = theme::button_width(ui, Some(AppIcon::Redo), &label);
    let gap = metrics::WINDOW_ROW_GAP_PX;
    let available = ui.available_width().max(1.0);
    let text_width = (available - button_width - gap).max(1.0);
    let hint = roles.hint(locale);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(text_width, metrics::WINDOW_CONTROL_HEIGHT_PX),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(roles.sentence(locale))
                            .size(metrics::WINDOW_TEXT_PX)
                            .color(if roles.implied {
                                theme::ThemeTokens::from_ui(ui).text_weak()
                            } else {
                                theme::ThemeTokens::from_ui(ui).text()
                            }),
                    )
                    .wrap(),
                )
                .on_hover_text(hint);
            },
        );
        swap = theme::quiet_icon_button(ui, AppIcon::Redo, &label, enabled)
            .on_hover_text(locale.tr(crate::i18n::message_id!("align-pair-swap-hint")))
            .clicked();
    });
    swap
}

#[cfg(test)]
mod tests;
