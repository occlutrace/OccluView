//! Contact details popover: patch rule, antagonist choice, and reading statistics.

use eframe::egui;
use occluview_contact::{format_contact_value_in, ContactStats};
use occluview_core::SceneMeshId;

use super::SceneContext;
use super::contact_length_unit;
use super::status_hint_key;
use crate::app::workspace::id::SceneKey;
use crate::app_settings::UnitDisplay;
use crate::contact::antagonist_candidates;
use crate::contact::state::{ContactPair, ContactStatus};
use crate::i18n::message_id;
use crate::ui::chip::chip;
use crate::ui::ui_theme;

/// Occupied rect the details popover published in egui temp memory, if it painted.
pub(in crate::app) fn occupied_contact_details_rect(
    ctx: &egui::Context,
    scene_key: SceneKey,
) -> Option<egui::Rect> {
    ctx.data(|data| data.get_temp(egui::Id::new(("contact_details_occupied_rect", scene_key))))
}

/// Width of the details popover, in points.
const DETAILS_WIDTH: f32 = 268.0;

/// Space kept between the popover and the viewport edge, in points.
const DETAILS_EDGE_MARGIN: f32 = 4.0;

impl SceneContext<'_> {
    /// Paint the details popover below the strip and apply its actions.
    pub(super) fn show_contact_details(
        &mut self,
        ui: &mut egui::Ui,
        bar: egui::Rect,
        shown: DetailsContent,
    ) {
        let locale = &self.ui.locale;
        let clip = ui.clip_rect();
        let width = DETAILS_WIDTH.min((clip.width() - DETAILS_EDGE_MARGIN * 2.0).max(0.0));
        let left = (bar.right() - width).max(clip.left() + DETAILS_EDGE_MARGIN);
        let top = bar.bottom() + 6.0;
        let available = (clip.bottom() - 4.0 - top).max(0.0);
        let rect = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(width, available));
        let flatten = self.tools.contacts.flatten_patches();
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
            ui_theme::overlay_frame(ui_theme::ThemeTokens::from_ui(ui)).show(ui, |ui| {
                ui.set_width(width - 20.0);
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                egui::ScrollArea::vertical()
                    .max_height((available - 16.0).max(0.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if chip(
                            ui,
                            ui.available_width(),
                            None,
                            &locale.tr(message_id!("contact-flatten")),
                            !busy,
                            flatten,
                        )
                        .on_hover_text(locale.tr(message_id!("contact-flatten-hint")))
                        .clicked()
                        {
                            toggle = Some(!flatten);
                        }
                        pick = paint_antagonist_picker(ui, &candidates, busy, locale);
                        if let Some(numbers) = shown.numbers {
                            paint_stats(
                                ui,
                                numbers,
                                locale,
                                self.persistence.settings.unit_display,
                            );
                        }
                        if let Some(sentence) = shown.sentence {
                            ui.label(
                                egui::RichText::new(locale.tr(sentence.key()))
                                    .color(ui_theme::ThemeTokens::from_ui(ui).text_weak())
                                    .size(11.0),
                            )
                            .on_hover_text(locale.tr(status_hint_key(sentence)));
                        }
                        let [red, green, blue, alpha] =
                            self.tools.contacts.scale().color_at(0.0);
                        let (swatch, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 2.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            swatch,
                            0.0,
                            egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha.max(90)),
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    locale.tr(message_id!("contact-details-close")),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            close = true;
                        }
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
        if let Some(antagonist) = pick {
            if self.tools.contacts.set_antagonist(antagonist) {
                self.mark_scene_materials_changed();
                self.submit_contacts_job();
            }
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
            .size(11.0)
            .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
    )
    .on_hover_text(locale.tr(message_id!("contact-antagonist-pick-hint")));
    for (id, name) in candidates {
        if chip(
            ui,
            ui.available_width(),
            None,
            &crate::ui::text_fit::shorten_tail(name),
            !busy,
            false,
        )
        .on_hover_text(name)
        .clicked()
        {
            pick = Some(*id);
        }
    }
    pick
}

/// Statistics and status sentence shown in the details popover.
#[derive(Clone, Copy)]
pub(super) struct DetailsContent {
    /// Latest measured statistics for the open reading.
    pub(super) numbers: Option<ContactStats>,
    /// Latest status sentence for the open reading.
    pub(super) sentence: Option<ContactStatus>,
}

/// Contact area, contact count, deepest penetration, and the area split left
/// and right of the subject's mean x.
fn paint_stats(
    ui: &mut egui::Ui,
    stats: ContactStats,
    locale: &crate::i18n::LocaleManager,
    unit: UnitDisplay,
) {
    // Area stays in mm²; depth follows the operator's unit preference.
    let depth_unit = contact_length_unit(unit);
    let number_format = locale.number_format();
    let rows = [
        (
            message_id!("contact-stats-area"),
            format!("{} mm²", number_format.decimal(stats.contact_area_mm2, 1)),
        ),
        (
            message_id!("contact-stats-contacts"),
            stats.contacts.to_string(),
        ),
        (
            message_id!("contact-stats-deepest"),
            format_contact_value_in(stats.deepest_mm, depth_unit),
        ),
        (
            message_id!("contact-stats-balance"),
            format!(
                "{} / {} mm²",
                number_format.decimal(stats.minus_x_area_mm2, 1),
                number_format.decimal(stats.plus_x_area_mm2, 1)
            ),
        ),
    ];
    egui::Grid::new("contact_details_stats")
        .num_columns(2)
        .spacing(egui::vec2(10.0, 3.0))
        .show(ui, |ui| {
            for (key, value) in rows {
                let label = ui.label(
                    egui::RichText::new(locale.tr(key))
                        .size(11.0)
                        .color(ui_theme::ThemeTokens::from_ui(ui).text_weak()),
                );
                // The balance row splits contact area at the subject's mean vertex x, not by contact count.
                if key == message_id!("contact-stats-balance") {
                    label.on_hover_text(locale.tr(message_id!("contact-stats-balance-hover")));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(value).size(11.5));
                });
                ui.end_row();
            }
        });
}
