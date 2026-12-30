//! Contact details popover: patch rule, antagonist choice, and reading statistics.

use eframe::egui;
use occluview_contact::{ContactStats, format_contact_value_in};
use occluview_core::SceneMeshId;

use super::SceneContext;
use super::status_hint_key;
use super::{contact_length_unit, contact_readout_text};
use crate::app::workspace::id::SceneKey;
use crate::contact::antagonist_candidates;
use crate::contact::state::{ContactPair, ContactStatus};
use crate::i18n::message_id;
use crate::settings::UnitDisplay;
use crate::ui::chip::{ChipState, chip};
use crate::ui::theme;

pub(in crate::app) fn occupied_contact_details_rect(
    ctx: &egui::Context,
    scene_key: SceneKey,
) -> Option<egui::Rect> {
    ctx.data(|data| data.get_temp(egui::Id::new(("contact_details_occupied_rect", scene_key))))
}

/// Width of the contact details popover in points.
const DETAILS_WIDTH: f32 = 268.0;

/// Below this much room under the bar the popover opens above it.
const DETAILS_MIN_HEIGHT: f32 = 160.0;

/// Horizontal inset of the details body, in points.
const DETAILS_BODY_INSET: f32 = 20.0;

/// Minimum alpha byte of the translucent scale swatch.
const MIN_SWATCH_ALPHA: u8 = 90;

impl SceneContext<'_> {
    pub(super) fn show_contact_details(
        &mut self,
        ui: &mut egui::Ui,
        bar: egui::Rect,
        shown: DetailsContent,
    ) {
        let clip = ui.clip_rect();
        let edge = theme::metrics::SPACE_XS;
        let width = DETAILS_WIDTH.min((clip.width() - edge * 2.0).max(0.0));
        let left = (bar.right() - width).max(clip.left() + edge);
        let below_top = bar.bottom() + theme::metrics::SPACE_S;
        let below = (clip.bottom() - edge - below_top).max(0.0);
        let above_bottom = bar.top() - theme::metrics::SPACE_S;
        let above = (above_bottom - clip.top() - edge).max(0.0);
        let (top, available) = if below < DETAILS_MIN_HEIGHT && above > below {
            // Sit on the bar once the last frame has told the popover's height.
            let height = occupied_contact_details_rect(ui.ctx(), self.scene_key)
                .map_or(above, |last| last.height().min(above));
            (above_bottom - height, above)
        } else {
            (below_top, below)
        };
        let rect = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(width, available));
        let busy = self.tools.contacts.is_busy();
        let mut toggle: Option<bool> = None;
        let mut close = false;
        let mut pick: Option<SceneMeshId> = None;
        let candidates = self
            .tools
            .contacts
            .pair()
            .map_or_else(Vec::new, |pair| self.antagonist_picks(pair));

        let details_response = ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_width(width);
            theme::overlay_frame(theme::ThemeTokens::from_ui(ui)).show(ui, |ui| {
                ui.set_width(width - DETAILS_BODY_INSET);
                ui.spacing_mut().item_spacing =
                    egui::vec2(theme::metrics::SPACE_S, theme::metrics::SPACE_XS);
                egui::ScrollArea::vertical()
                    // The default floor would push the popover out of a short viewport.
                    .min_scrolled_height(0.0)
                    .max_height((available - theme::metrics::SPACE_XL).max(0.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let actions = self.show_contact_details_body(ui, shown, &candidates, busy);
                        toggle = actions.0;
                        pick = actions.1;
                        close = actions.2;
                    });
            });
        });
        // Store the popover's extent for click ownership and hover checks.
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::new(("contact_details_occupied_rect", self.scene_key)),
                details_response.response.rect,
            );
        });

        self.apply_details_actions(toggle, pick, close);
    }

    fn show_contact_details_body(
        &self,
        ui: &mut egui::Ui,
        shown: DetailsContent,
        candidates: &[(SceneMeshId, String)],
        busy: bool,
    ) -> (Option<bool>, Option<SceneMeshId>, bool) {
        let locale = &self.ui.locale;
        let flatten = self.tools.contacts.flatten_patches();
        let mut toggle = None;
        let mut close = false;
        if chip(
            ui,
            ui.available_width(),
            None,
            &locale.tr(message_id!("contact-flatten")),
            ChipState::new(!busy, flatten),
        )
        .on_hover_text(locale.tr(message_id!("contact-flatten-hint")))
        .clicked()
        {
            toggle = Some(!flatten);
        }
        let pick = paint_antagonist_picker(ui, candidates, busy, locale);
        if let Some(numbers) = shown.numbers {
            paint_stats(ui, numbers, locale, self.persistence.settings.unit_display);
        }
        if let Some(sentence) = shown.sentence {
            ui.label(
                egui::RichText::new(locale.tr(sentence.key()))
                    .color(theme::ThemeTokens::from_ui(ui).text_weak())
                    .size(theme::metrics::FONT_SMALL_PX),
            )
            .on_hover_text(locale.tr(status_hint_key(sentence)));
        }
        let [red, green, blue, alpha] = self.tools.contacts.scale().color_at(0.0);
        let (swatch, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
        ui.painter().rect_filled(
            swatch,
            0.0,
            egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha.max(MIN_SWATCH_ALPHA)),
        );
        let link = egui::Button::new(locale.tr(message_id!("contact-details-close"))).frame(false);
        if ui.add(theme::RingedButton::around(link)).clicked() {
            close = true;
        }
        (toggle, pick, close)
    }

    fn antagonist_picks(&self, pair: ContactPair) -> Vec<(SceneMeshId, String)> {
        self.document.scene.as_ref().map_or_else(Vec::new, |scene| {
            antagonist_candidates(scene, pair.subject)
                .into_iter()
                .filter(|id| *id != pair.antagonist)
                .filter_map(|id| self.layer_display_name(id).map(|name| (id, name)))
                .collect()
        })
    }

    fn apply_details_actions(
        &mut self,
        toggle: Option<bool>,
        pick: Option<SceneMeshId>,
        close: bool,
    ) {
        if let Some(next) = toggle {
            self.set_contacts_flatten_patches(next);
        }
        if let Some(antagonist) = pick
            && self.tools.contacts.set_antagonist(antagonist)
        {
            self.mark_scene_materials_changed();
            self.submit_contacts_job();
        }
        if close {
            self.tools.contacts.toggle_details();
        }
    }
}

fn paint_antagonist_picker(
    ui: &mut egui::Ui,
    candidates: &[(SceneMeshId, String)],
    busy: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<SceneMeshId> {
    if candidates.is_empty() {
        return None;
    }
    let mut pick = None;
    ui.label(
        egui::RichText::new(locale.tr(message_id!("contact-antagonist-pick")))
            .size(theme::metrics::FONT_SMALL_PX)
            .color(theme::ThemeTokens::from_ui(ui).text_muted()),
    )
    .on_hover_text(locale.tr(message_id!("contact-antagonist-pick-hint")));
    for (id, name) in candidates {
        if chip(
            ui,
            ui.available_width(),
            None,
            &crate::ui::text_fit::shorten_tail(name),
            ChipState::new(!busy, false),
        )
        .on_hover_text(name)
        .clicked()
        {
            pick = Some(*id);
        }
    }
    pick
}

#[derive(Clone, Copy)]
pub(super) struct DetailsContent {
    pub(super) numbers: Option<ContactStats>,
    pub(super) sentence: Option<ContactStatus>,
}

/// Contact area, contact count, deepest penetration, and the left-right area split.
fn paint_stats(
    ui: &mut egui::Ui,
    stats: ContactStats,
    locale: &crate::i18n::LocaleManager,
    unit: UnitDisplay,
) {
    // Area stays in mm²; depth follows the operator's unit preference.
    let depth_unit = contact_length_unit(unit);
    let number_format = locale.number_format();
    let area_suffix = locale.tr(message_id!("unit-mm2-suffix"));
    let rows = [
        (
            message_id!("contact-stats-area"),
            format!(
                "{} {area_suffix}",
                number_format.decimal(stats.contact_area_mm2, 1)
            ),
        ),
        (
            message_id!("contact-stats-contacts"),
            stats.contacts.to_string(),
        ),
        (
            message_id!("contact-stats-deepest"),
            format_contact_value_in(stats.deepest_mm, depth_unit, &contact_readout_text(locale)),
        ),
        (
            message_id!("contact-stats-balance"),
            format!(
                "{} / {} {area_suffix}",
                number_format.decimal(stats.minus_x_area_mm2, 1),
                number_format.decimal(stats.plus_x_area_mm2, 1)
            ),
        ),
    ];
    egui::Grid::new("contact_details_stats")
        .num_columns(2)
        .spacing(egui::vec2(
            theme::metrics::SPACE_L,
            theme::metrics::SPACE_2XS,
        ))
        .show(ui, |ui| {
            for (key, value) in rows {
                let label = ui.label(
                    egui::RichText::new(locale.tr(key))
                        .size(theme::metrics::FONT_SMALL_PX)
                        .color(theme::ThemeTokens::from_ui(ui).text_weak()),
                );
                // Balance row splits contact area at the subject's mean vertex x, not by
                // contact count.
                if key == message_id!("contact-stats-balance") {
                    label.on_hover_text(locale.tr(message_id!("contact-stats-balance-hover")));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(value).size(theme::metrics::FONT_BODY_PX));
                });
                ui.end_row();
            }
        });
}
