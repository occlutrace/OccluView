//! Horizontal controls and legend for an open contact reading.

use eframe::egui;
use occluview_contact::{ContactScale, LOAD_MAX_MM, LOAD_MIN_MM};

use super::SceneContext;
use super::details::DetailsContent;
use super::status_hint_key;
use crate::app::workspace::id::SceneKey;
use crate::contact::state::{ContactMode, ContactStatus};
use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Height of the contact bar in points.
const BAR_HEIGHT: f32 = 42.0;

/// Top inset of the contact bar in points.
const BAR_TOP_INSET: f32 = 10.0;

/// Height of the compact contact legend in points.
const LEGEND_HEIGHT: f32 = 10.0;

/// Height of a legend end label in points.
const LEGEND_LABEL_HEIGHT: f32 = 11.0;

/// Minimum width of a legend end label in points.
const LEGEND_LABEL_MIN_WIDTH: f32 = 150.0;

/// Narrowest legend width, in points, at which the strip paints the legend.
pub(super) const LEGEND_MIN_WIDTH: f32 = 100.0;

/// Maximum width of the contact legend in points.
const LEGEND_MAX_WIDTH: f32 = 260.0;

const LEGEND_STEPS: usize = 96;

/// Fixed width of a contact mode button in points.
const MODE_BUTTON_WIDTH: f32 = 88.0;

/// Width of the contact load slider in points.
const SLIDER_WIDTH: f32 = 196.0;

/// Width of the numeric load value field in points.
const LOAD_VALUE_WIDTH: f32 = 52.0;

/// Height of a contact status chip in points.
const CHIP_HEIGHT: f32 = 26.0;

/// Width of the contact details toggle in points.
const DETAILS_BUTTON_WIDTH: f32 = 92.0;

/// Maximum width of the contact bar in points.
const BAR_MAX_WIDTH: f32 = 940.0;

/// Minimum viewport width for placing the bar beside Layers.
const BAR_SIDE_MIN_WIDTH: f32 = 520.0;

/// Width reserved for the busy spinner in the action row, in points.
const BUSY_SPINNER_ACTIONS_WIDTH: f32 = 22.0;

/// Size of the busy spinner, in points.
const BUSY_SPINNER_SIZE_PX: f32 = 14.0;

/// Minimum width of the load slider, in points.
const LOAD_SLIDER_MIN_WIDTH: f32 = 120.0;

/// Smallest width of the retry chip, in points.
const RETRY_CHIP_MIN_WIDTH: f32 = 78.0;

/// Minimum load control width that shows its numeric value, in points.
const LOAD_VALUE_MIN_WIDTH: f32 = 170.0;

/// Height of the load slider and value editor, in points.
const LOAD_CONTROL_HEIGHT_PX: f32 = 18.0;

/// Drag speed of the load value editor, in millimeters per point.
const LOAD_DRAG_SPEED: f64 = 0.01;

/// Font size of the legend end labels, in points.
const LEGEND_FONT_PX: f32 = 9.0;

/// Width of the contact bar close target in points.
const CLOSE_BUTTON_WIDTH: f32 = 26.0;

/// Horizontal inner margin of `theme::overlay_frame()`.
const FRAME_PADDING_X: f32 = 10.0;

#[derive(Default)]
struct ContactBarRequest {
    close: bool,
    mode: Option<ContactMode>,
    load_mm: Option<f64>,
    retry: bool,
    open_details: bool,
}

impl SceneContext<'_> {
    /// Paint the strip and details popover; returns whether the pointer is over the strip.
    pub(in crate::app) fn show_contact_bar(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
        ctx: &egui::Context,
    ) -> bool {
        ctx.data_mut(|data| {
            data.remove::<egui::Rect>(egui::Id::new(("contact_bar_occupied_rect", self.scene_key)));
            data.remove::<egui::Rect>(egui::Id::new((
                "contact_details_occupied_rect",
                self.scene_key,
            )));
        });
        if !self.tools.contacts.is_open() {
            return false;
        }

        let mut request = ContactBarRequest::default();
        let mut load_mm = self.tools.contacts.load_mm();
        let mode = self.tools.contacts.mode();
        let scale = self.tools.contacts.scale();
        let busy = self.tools.contacts.is_busy();
        let status = self.tools.contacts.status();
        let numbers = self.tools.contacts.stats();
        let refused = self.tools.contacts.refused();
        let title = self.contact_bar_title();
        let details_open = self.tools.contacts.details_open();

        let locale = &self.ui.locale;
        let rect = self.scene_contact_bar_rect(ctx, viewport_rect);
        let response = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                let inner = rect.shrink2(egui::vec2(FRAME_PADDING_X, 0.0));
                ui.set_width(inner.width());
                ui.set_height(rect.height());
                ui.set_max_width(inner.width());
                theme::overlay_frame(theme::ThemeTokens::from_ui(ui)).show(ui, |ui| {
                    ui.set_max_width(inner.width());
                    paint_strip(
                        ui,
                        rect,
                        StripView {
                            locale,
                            title: &title,
                            mode,
                            scale,
                            load_mm: &mut load_mm,
                            details_open,
                            busy,
                            refused,
                            status,
                        },
                        &mut request,
                    );
                });
            })
            .response;

        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::new(("contact_bar_occupied_rect", self.scene_key)),
                response.rect,
            );
        });

        self.apply_contact_bar_request(ctx, request);

        let hovered = response.hovered();

        if self.tools.contacts.details_open() {
            self.show_contact_details(
                ui,
                rect,
                DetailsContent {
                    numbers,
                    sentence: status,
                },
            );
        }
        hovered
    }

    /// Rect the bar occupies at this viewport, clear of the Layers panel.
    pub(in crate::app) fn scene_contact_bar_rect(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
    ) -> egui::Rect {
        let layers = self.layers_panel_rect(ctx, viewport_rect);
        contact_bar_rect_avoiding_layers(
            viewport_rect,
            layers.intersects(viewport_rect).then_some(layers),
        )
    }

    fn apply_contact_bar_request(&mut self, ctx: &egui::Context, request: ContactBarRequest) {
        if request.close {
            self.close_contacts(ctx);
            return;
        }
        if request.open_details {
            self.tools.contacts.toggle_details();
        }
        let mode_changed = request
            .mode
            .is_some_and(|mode| self.tools.contacts.set_mode(mode));
        let load_changed = request
            .load_mm
            .is_some_and(|mm| self.tools.contacts.set_load_mm(mm));
        if mode_changed || load_changed {
            self.mark_scene_materials_changed();
        }
        if request.retry {
            self.tools.contacts.forget_failure();
            self.submit_contacts_job();
        }
    }

    fn contact_bar_title(&self) -> String {
        let Some(pair) = self.tools.contacts.pair() else {
            return self.ui.locale.tr(crate::i18n::message_id!("contact-title"));
        };
        let subject = self.layer_display_name(pair.subject).unwrap_or_else(|| {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("contact-unknown-layer"))
        });
        let against = self.layer_display_name(pair.antagonist).unwrap_or_else(|| {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("contact-unknown-layer"))
        });
        self.ui.locale.tr_with(
            crate::i18n::message_id!("contact-against"),
            &[("subject", &subject), ("antagonist", &against)],
        )
    }
}

struct StripView<'a> {
    locale: &'a crate::i18n::LocaleManager,
    title: &'a str,
    mode: ContactMode,
    scale: ContactScale,
    load_mm: &'a mut f64,
    details_open: bool,
    busy: bool,
    refused: bool,
    status: Option<ContactStatus>,
}

fn paint_strip(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    view: StripView<'_>,
    request: &mut ContactBarRequest,
) {
    let locale = view.locale;
    ui.spacing_mut().item_spacing = egui::vec2(theme::metrics::SPACE_M, 0.0);
    ui.horizontal_centered(|ui| {
        paint_identity(ui, view.title);
        ui.add_space(2.0);
        paint_mode_pair(ui, locale, view.mode, request);
        theme::vertical_divider(ui, CHIP_HEIGHT - theme::metrics::SPACE_M);

        let retry_width = retry_chip_width(ui, locale);
        let actions_width = DETAILS_BUTTON_WIDTH
            + CLOSE_BUTTON_WIDTH
            + ui.spacing().item_spacing.x * 2.0
            + if view.refused {
                retry_width + ui.spacing().item_spacing.x
            } else {
                0.0
            }
            + if view.busy {
                BUSY_SPINNER_ACTIONS_WIDTH
            } else {
                0.0
            };
        let bar_width = rect.width() - FRAME_PADDING_X * 2.0;
        let legend_left = ui.cursor().min.x - (rect.left() + FRAME_PADDING_X);
        let legend_width = contact_bar_legend_width(bar_width, legend_left, actions_width);
        if legend_width >= LEGEND_MIN_WIDTH {
            paint_legend(ui, view.scale, legend_width, locale);
            ui.add_space(2.0);
        }

        let status = view.status.filter(|status| {
            !matches!(
                status,
                ContactStatus::Measuring | ContactStatus::Remeasuring
            )
        });
        let used = (ui.min_rect().right() - rect.left() - FRAME_PADDING_X).max(0.0)
            + ui.spacing().item_spacing.x;
        // The sentence explains the map, so the slider makes room for it.
        let reserved = status.map_or(0.0, |status| status_width(ui, locale, status));
        let load_width = (bar_width - used - actions_width - reserved)
            .clamp(LOAD_SLIDER_MIN_WIDTH, SLIDER_WIDTH);
        paint_load(ui, locale, view.load_mm, request, load_width);
        if view.busy {
            ui.add(egui::Spinner::new().size(BUSY_SPINNER_SIZE_PX));
        }
        if let Some(status) = status {
            let actions_left = rect.right() - FRAME_PADDING_X - actions_width;
            paint_status(ui, locale, status, actions_left);
        }

        let actions_rect = egui::Rect::from_min_size(
            egui::pos2(
                rect.right() - FRAME_PADDING_X - actions_width,
                ui.min_rect().center().y - CHIP_HEIGHT * 0.5,
            ),
            egui::vec2(actions_width, CHIP_HEIGHT),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(actions_rect), |ui| {
            ui.set_width(actions_width);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                paint_close_control(ui, locale, request);
                paint_details_toggle(ui, locale, view.details_open, request);
                if view.refused && paint_retry_chip(ui, locale, retry_width, !view.busy) {
                    request.retry = true;
                }
            });
        });
    });
}

fn paint_close_control(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    request: &mut ContactBarRequest,
) {
    let (close_rect, close_response) = ui.allocate_exact_size(
        egui::vec2(CLOSE_BUTTON_WIDTH, CHIP_HEIGHT),
        egui::Sense::click(),
    );
    crate::ui::accessibility::button(
        &close_response,
        &locale.tr(crate::i18n::message_id!("contact-close-hint")),
        true,
        None,
    );
    crate::ui::icons::paint(
        ui.painter(),
        close_rect.shrink(theme::metrics::SPACE_XS),
        AppIcon::Close,
        if close_response.hovered() {
            theme::ThemeTokens::from_ui(ui).accent()
        } else {
            theme::ThemeTokens::from_ui(ui).text_weak()
        },
    );
    theme::paint_focus_ring(
        ui.painter(),
        &close_response,
        close_rect,
        theme::metrics::RADIUS_CELL_PX,
        theme::ThemeTokens::from_ui(ui).accent(),
    );
    if close_response
        .on_hover_text(locale.tr(crate::i18n::message_id!("contact-close-hint")))
        .clicked()
    {
        request.close = true;
    }
}

/// Width the status sentence and its gap take in the strip.
fn status_width(ui: &egui::Ui, locale: &crate::i18n::LocaleManager, status: ContactStatus) -> f32 {
    let sentence = ui.painter().layout_no_wrap(
        locale.tr(status.key()),
        egui::FontId::proportional(theme::metrics::FONT_SMALL_PX),
        theme::ThemeTokens::from_ui(ui).text_weak(),
    );
    sentence.size().x + ui.spacing().item_spacing.x
}

/// The sentence gives way to the pinned actions; the details popover repeats it in full.
fn paint_status(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    status: ContactStatus,
    actions_left: f32,
) {
    let room = actions_left - ui.cursor().min.x - ui.spacing().item_spacing.x;
    if room < theme::metrics::ICON_STANDARD_PX {
        return;
    }
    let text = egui::RichText::new(locale.tr(status.key()))
        .size(theme::metrics::FONT_SMALL_PX)
        .color(theme::ThemeTokens::from_ui(ui).text_weak());
    ui.allocate_ui_with_layout(
        egui::vec2(room, CHIP_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(egui::Label::new(text).truncate())
                .on_hover_text(locale.tr(status_hint_key(status)));
        },
    );
}

/// Wide enough for the retry word in the active language.
fn retry_chip_width(ui: &egui::Ui, locale: &crate::i18n::LocaleManager) -> f32 {
    let label = ui.painter().layout_no_wrap(
        locale.tr(crate::i18n::message_id!("contact-retry")),
        egui::FontId::proportional(theme::metrics::FONT_BODY_PX),
        theme::ThemeTokens::from_ui(ui).text(),
    );
    (label.size().x + theme::metrics::SPACE_M * 2.0).max(RETRY_CHIP_MIN_WIDTH)
}

fn paint_retry_chip(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    width: f32,
    enabled: bool,
) -> bool {
    crate::ui::chip::chip(
        ui,
        width,
        None,
        &locale.tr(crate::i18n::message_id!("contact-retry")),
        crate::ui::chip::ChipState::new(enabled, false),
    )
    .clicked()
}

/// Width the legend may take before it crowds the depth slider and pinned actions.
pub(super) fn contact_bar_legend_width(
    bar_width: f32,
    legend_left: f32,
    actions_width: f32,
) -> f32 {
    let reserved = legend_left + theme::metrics::SPACE_M + SLIDER_WIDTH + actions_width + 2.0;
    (bar_width - reserved).clamp(0.0, LEGEND_MAX_WIDTH)
}

/// Keep the bar beside Layers when it fits, otherwise below.
#[cfg(test)]
pub(super) fn contact_bar_rect(viewport_rect: egui::Rect, layer_count: usize) -> egui::Rect {
    let layers = (layer_count > 0)
        .then(|| crate::layers_overlay::layer_overlay_rect(viewport_rect, layer_count));
    contact_bar_rect_avoiding_layers(viewport_rect, layers)
}

fn contact_bar_rect_avoiding_layers(
    viewport_rect: egui::Rect,
    layers: Option<egui::Rect>,
) -> egui::Rect {
    let side_left = layers.map_or(viewport_rect.left() + theme::metrics::SPACE_XL, |rect| {
        rect.right() + theme::metrics::SPACE_L
    });
    let right = viewport_rect.right() - theme::metrics::SPACE_XL;
    let (left, top) = if right - side_left >= BAR_SIDE_MIN_WIDTH {
        (side_left, viewport_rect.top() + BAR_TOP_INSET)
    } else {
        (
            viewport_rect.left() + theme::metrics::SPACE_XL,
            layers.map_or(viewport_rect.top() + BAR_TOP_INSET, |rect| {
                rect.bottom() + theme::metrics::SPACE_M
            }),
        )
    };
    let width = (right - left).clamp(0.0, BAR_MAX_WIDTH);
    egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(width, BAR_HEIGHT))
}

fn paint_identity(ui: &mut egui::Ui, title: &str) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(
            theme::metrics::ICON_STANDARD_PX,
            theme::metrics::ICON_STANDARD_PX,
        ),
        egui::Sense::hover(),
    );
    crate::ui::icons::paint(
        ui.painter(),
        rect,
        AppIcon::Contacts,
        theme::ThemeTokens::from_ui(ui).accent(),
    );
    response.on_hover_text(title);
}

fn paint_mode_pair(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    mode: ContactMode,
    request: &mut ContactBarRequest,
) {
    for choice in ContactMode::ALL {
        if crate::ui::chip::chip(
            ui,
            MODE_BUTTON_WIDTH,
            None,
            &locale.tr(choice.label_key()),
            crate::ui::chip::ChipState::new(true, mode == choice),
        )
        .on_hover_text(locale.tr(choice.hint_key()))
        .clicked()
        {
            request.mode = Some(choice);
        }
    }
}

fn paint_load(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    load_mm: &mut f64,
    request: &mut ContactBarRequest,
    width: f32,
) {
    let show_value = width >= LOAD_VALUE_MIN_WIDTH;
    ui.allocate_ui_with_layout(
        egui::vec2(width, CHIP_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let label = locale.tr(crate::i18n::message_id!("contact-load-label"));
            let label_response = ui.label(
                egui::RichText::new(label.clone())
                    .size(theme::metrics::FONT_CAPTION_PX)
                    .color(theme::ThemeTokens::from_ui(ui).text_weak()),
            );
            let item_spacing = ui.spacing().item_spacing.x;
            let value_width = if show_value { LOAD_VALUE_WIDTH } else { 0.0 };
            let slider_width = (width
                - label_response.rect.width()
                - item_spacing * if show_value { 2.0 } else { 1.0 }
                - value_width)
                .max(theme::metrics::SPACE_2XL);
            ui.spacing_mut().slider_width = slider_width;
            let slider = ui
                .add_sized(
                    egui::vec2(slider_width, LOAD_CONTROL_HEIGHT_PX),
                    egui::Slider::new(load_mm, LOAD_MIN_MM..=LOAD_MAX_MM).show_value(false),
                )
                .labelled_by(label_response.id)
                .on_hover_text(locale.tr(crate::i18n::message_id!("contact-load-hint")));
            crate::ui::accessibility::slider(&slider, &label, true, *load_mm);
            let value_changed = if show_value {
                let value = ui
                    .add_sized(
                        egui::vec2(LOAD_VALUE_WIDTH, LOAD_CONTROL_HEIGHT_PX),
                        egui::DragValue::new(load_mm)
                            .speed(LOAD_DRAG_SPEED)
                            .range(LOAD_MIN_MM..=LOAD_MAX_MM)
                            .fixed_decimals(2)
                            .suffix(format!(
                                " {}",
                                locale.tr(crate::i18n::message_id!("unit-mm-suffix"))
                            )),
                    )
                    .labelled_by(label_response.id);
                crate::ui::accessibility::spin_button(&value, &label, true);
                value.changed()
            } else {
                false
            };
            if slider.changed() || value_changed {
                request.load_mm = Some(*load_mm);
            }
        },
    );
}

fn paint_details_toggle(
    ui: &mut egui::Ui,
    locale: &crate::i18n::LocaleManager,
    open: bool,
    request: &mut ContactBarRequest,
) {
    if crate::ui::chip::chip(
        ui,
        DETAILS_BUTTON_WIDTH,
        None,
        &locale.tr(crate::i18n::message_id!("contact-details")),
        crate::ui::chip::ChipState::new(true, open),
    )
    .on_hover_text(locale.tr(crate::i18n::message_id!("contact-details-hint")))
    .clicked()
    {
        request.open_details = true;
    }
}

fn paint_legend(
    ui: &mut egui::Ui,
    scale: ContactScale,
    width: f32,
    locale: &crate::i18n::LocaleManager,
) {
    let law = scale.law();
    let far = law.paint_far_mm;
    let number_format = locale.number_format();
    // Clamped no deeper than the zero-gap stop.
    let deepest = scale.stop_mm(law.stops.len().saturating_sub(1)).min(0.0);
    let width = width.clamp(LEGEND_MIN_WIDTH, LEGEND_MAX_WIDTH);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, LEGEND_HEIGHT + LEGEND_LABEL_HEIGHT),
        egui::Sense::hover(),
    );
    let gap_label = locale.tr_with(
        crate::i18n::message_id!("contact-legend-gap"),
        &[("mm", &number_format.decimal(far, 2))],
    );
    let penetration_label = locale.tr_with(
        crate::i18n::message_id!("contact-legend-deepest"),
        &[("mm", &number_format.decimal(-deepest, 2))],
    );
    response.on_hover_text(format!("{gap_label}\n{penetration_label}"));
    let ramp = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), LEGEND_HEIGHT));
    let painter = ui.painter();
    #[expect(
        clippy::cast_precision_loss,
        reason = "The 96 legend steps and their indices fit f32 exactly."
    )]
    let steps = LEGEND_STEPS as f32;
    for step in 0..LEGEND_STEPS {
        #[expect(
            clippy::cast_precision_loss,
            reason = "The 96 legend steps and their indices fit f32 exactly."
        )]
        let fraction = step as f32 / steps;
        let signed = f64::from(fraction).mul_add(deepest - far, far);
        let [red, green, blue, alpha] = scale.color_at(signed);
        let cell = egui::Rect::from_min_size(
            egui::pos2(ramp.left() + fraction * ramp.width(), ramp.top()),
            egui::vec2(ramp.width() / steps + 1.0, ramp.height()),
        );
        painter.rect_filled(cell, 0.0, theme::ThemeTokens::from_ui(ui).panel_fill());
        painter.rect_filled(
            cell,
            0.0,
            egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha),
        );
    }
    painter.rect_stroke(
        ramp,
        2.0,
        egui::Stroke::new(1.0, theme::ThemeTokens::from_ui(ui).hairline()),
        egui::StrokeKind::Inside,
    );

    if ramp.width() < LEGEND_LABEL_MIN_WIDTH {
        return;
    }
    let label_y = ramp.bottom() + 1.0;
    painter.text(
        egui::pos2(ramp.left(), label_y),
        egui::Align2::LEFT_TOP,
        gap_label,
        egui::FontId::proportional(LEGEND_FONT_PX),
        theme::ThemeTokens::from_ui(ui).text_muted(),
    );
    painter.text(
        egui::pos2(ramp.right(), label_y),
        egui::Align2::RIGHT_TOP,
        penetration_label,
        egui::FontId::proportional(LEGEND_FONT_PX),
        theme::ThemeTokens::from_ui(ui).text_muted(),
    );
}

/// Occupied rect the strip published in egui temp memory, if it painted.
pub(in crate::app) fn occupied_contact_bar_rect(
    ctx: &egui::Context,
    scene_key: SceneKey,
) -> Option<egui::Rect> {
    ctx.data(|data| data.get_temp(egui::Id::new(("contact_bar_occupied_rect", scene_key))))
}

#[cfg(test)]
mod tests;
