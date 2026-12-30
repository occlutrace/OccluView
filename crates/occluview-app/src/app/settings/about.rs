//! About dialog: header, links, version details, and dialog layout.

use eframe::egui;

use crate::app::SceneContext;
use crate::app::information_dialog::InformationDialog;
use crate::desktop::graphics_info;
use crate::i18n::catalog::args;
use crate::i18n::{LocaleManager, message_id};
use crate::ui::accessibility::link;
use crate::ui::icons::{AppIcon, paint};
use crate::ui::modal_surface::{DialogSpec, show_dialog};
use crate::ui::theme::{ThemeTokens, metrics};

/// Egui area id of the About card, also used by its layout test.
pub(super) const ABOUT_DIALOG_ID: &str = "occluview-about-dialog-v2";

impl SceneContext<'_> {
    /// Show the About card while About is the active information dialog.
    pub(in crate::app) fn show_about_dialog(&mut self, ctx: &egui::Context) {
        if self.ui.information_dialog != InformationDialog::About {
            return;
        }

        let tokens = ThemeTokens::from_context(ctx);
        let mut open_third_party = false;
        let mut open_url = None;
        let logo = self.app_logo_texture(ctx).cloned();
        let graphics = graphics_info::graphics();
        let close_label = self.ui.locale.tr(message_id!("help-close"));
        let title = self.ui.locale.tr(message_id!("about-title"));

        let modal_response = show_dialog(
            ctx,
            egui::Id::new(ABOUT_DIALOG_ID),
            egui::vec2(ABOUT_DIALOG_WIDTH_PX, ABOUT_DIALOG_HEIGHT_PX),
            DialogSpec {
                title: &title,
                icon: None,
                close_label: &close_label,
            },
            |ui| {
                about_header(ui, &self.ui.locale, logo.as_ref(), graphics);

                ui.add_space(metrics::WINDOW_ROW_GAP_PX);
                // A narrow window shrinks the links instead of widening the card.
                let action_width = ((ui.available_width() - metrics::SPACE_S) * 0.5)
                    .clamp(0.0, ABOUT_ACTION_WIDTH);
                let row_width = action_width * 2.0 + metrics::SPACE_S;
                centered_about_row(ui, row_width, |ui| {
                    ui.spacing_mut().item_spacing.x = metrics::SPACE_S;
                    if about_link_clicked(
                        ui,
                        action_width,
                        AppIcon::Globe,
                        &self.ui.locale.tr(message_id!("about-website")),
                    ) {
                        open_url = Some("https://occlutrace.ai");
                    }
                    if about_link_clicked(
                        ui,
                        action_width,
                        AppIcon::Github,
                        &self.ui.locale.tr(message_id!("about-source")),
                    ) {
                        open_url = Some("https://github.com/occlutrace/OccluView");
                    }
                });
                ui.add_space(metrics::SPACE_2XS);
                centered_about_row(ui, row_width, |ui| {
                    if about_link_clicked(
                        ui,
                        row_width,
                        AppIcon::Licenses,
                        &self.ui.locale.tr(message_id!("about-licenses")),
                    ) {
                        open_third_party = true;
                    }
                });
                ui.add_space(metrics::SPACE_2XS);
                ui.add_space(metrics::SPACE_2XS);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(self.ui.locale.tr(message_id!("about-license-kind")))
                            .size(metrics::WINDOW_SECONDARY_PX)
                            .color(tokens.text_weak()),
                    );
                });
            },
        );

        if let Some(url) = open_url {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        if open_third_party {
            self.ui.information_dialog = InformationDialog::ThirdPartyNotices;
        } else if modal_response.should_close() {
            self.ui.information_dialog = InformationDialog::None;
        }
    }
}

/// The logo, name, tagline, version and graphics adapter.
fn about_header(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    logo: Option<&egui::TextureHandle>,
    graphics: Option<&str>,
) {
    let tokens = ThemeTokens::from_ui(ui);
    ui.vertical_centered(|ui| {
        if let Some(logo) = logo {
            ui.add(egui::Image::new((
                logo.id(),
                egui::Vec2::splat(ABOUT_LOGO_SIZE_PX),
            )));
        }
        ui.label(
            egui::RichText::new(locale.tr(message_id!("about-tagline")))
                .size(metrics::WINDOW_SECONDARY_PX)
                .color(tokens.text_weak()),
        );
        ui.label(
            egui::RichText::new(locale.text_with(
                message_id!("about-version"),
                Some(&args(&[("version", env!("CARGO_PKG_VERSION"))])),
            ))
            .size(metrics::WINDOW_SECONDARY_PX)
            .color(tokens.text_weak()),
        );
        if let Some(adapter) = graphics {
            // The card shows the card's name; the driver details stay on hover.
            let name = adapter.split(" (").next().unwrap_or(adapter);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(locale.text_with(
                        message_id!("about-graphics"),
                        Some(&args(&[("adapter", name)])),
                    ))
                    .size(metrics::WINDOW_SECONDARY_PX)
                    .color(tokens.text_weak()),
                )
                .truncate(),
            )
            .on_hover_text(adapter);
        }
    });
}

/// Width of the About modal in points.
const ABOUT_DIALOG_WIDTH_PX: f32 = 320.0;

/// Height of the About modal in points.
const ABOUT_DIALOG_HEIGHT_PX: f32 = 260.0;

/// Edge length of the About logo in points.
const ABOUT_LOGO_SIZE_PX: f32 = 48.0;

/// Size of an About link icon in points.
const ABOUT_LINK_ICON_PX: f32 = 14.0;

/// Gap between an About link icon and its label in points.
const ABOUT_LINK_GAP_PX: f32 = 7.0;

/// Widest About action link in points.
const ABOUT_ACTION_WIDTH: f32 = 132.0;

/// Height of an About action row in points.
const ABOUT_ACTION_ROW_HEIGHT: f32 = metrics::WINDOW_CONTROL_HEIGHT_PX;

/// Opacity of the hover fill behind about links.
const ABOUT_LINK_HOVER_OPACITY: f32 = 0.08;

/// Centers a fixed-width row without expanding the modal vertically.
fn centered_about_row(
    ui: &mut egui::Ui,
    content_width: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ABOUT_ACTION_ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let gutter = ((ui.available_width() - content_width) * 0.5).max(0.0);
            ui.add_space(gutter);
            add_contents(ui);
        },
    );
}

fn about_link_clicked(ui: &mut egui::Ui, width: f32, icon: AppIcon, label: &str) -> bool {
    let tokens = ThemeTokens::from_ui(ui);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, ABOUT_ACTION_ROW_HEIGHT),
        egui::Sense::click(),
    );
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            metrics::RADIUS_CONTROL_PX,
            tokens.accent().gamma_multiply(ABOUT_LINK_HOVER_OPACITY),
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            metrics::RADIUS_CONTROL_PX,
            egui::Stroke::new(1.0_f32, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    link(&response, label, true);
    let ink = tokens.text();
    let font = egui::FontId::proportional(metrics::WINDOW_TEXT_PX);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, ink);
    let icon_side = ABOUT_LINK_ICON_PX;
    let content_width = icon_side + ABOUT_LINK_GAP_PX + galley.size().x;
    let content_left = rect.center().x - content_width * 0.5;
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(content_left + icon_side * 0.5, rect.center().y),
        egui::Vec2::splat(icon_side),
    );
    paint(ui.painter(), icon_rect, icon, tokens.text_weak());
    ui.painter().galley(
        egui::pos2(
            icon_rect.right() + ABOUT_LINK_GAP_PX,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        ink,
    );
    response.clicked()
}
