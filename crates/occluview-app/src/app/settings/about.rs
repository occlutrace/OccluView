use eframe::egui;

use crate::app::information_dialog::InformationDialog;
use crate::app::SceneContext;
use crate::desktop::graphics_info;
use crate::i18n::message_id;
use crate::i18n::LocaleManager;
use crate::ui::icons::AppIcon;
use crate::ui::modal_surface::show_information_modal;
use crate::ui::ui_theme;

/// Egui area id of the About card, also used by its layout test.
pub(super) const ABOUT_DIALOG_ID: &str = "occluview-about-dialog-v2";

impl SceneContext<'_> {
    /// Show the About card while About is the active information dialog.
    pub(in crate::app) fn show_about_dialog(&mut self, ctx: &egui::Context) {
        if self.ui.information_dialog != InformationDialog::About {
            return;
        }

        let mut close = false;
        let mut open_third_party = false;
        let mut open_url = None;
        let logo = self.app_logo_texture(ctx).cloned();
        let graphics = graphics_info::graphics();

        let modal_response = show_information_modal(
            ctx,
            egui::Id::new(ABOUT_DIALOG_ID),
            egui::vec2(320.0, 282.0),
            &self.ui.locale.tr(message_id!("help-close")),
            |ui| {
                ui.set_width(304.0_f32.min(ui.available_width()));
                about_header(ui, &self.ui.locale, logo.as_ref(), graphics);

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                centered_about_row(ui, ABOUT_ACTION_WIDTH * 2.0 + ABOUT_ACTION_GAP, |ui| {
                    ui.spacing_mut().item_spacing.x = ABOUT_ACTION_GAP;
                    if about_link_clicked(
                        ui,
                        ABOUT_ACTION_WIDTH,
                        AppIcon::Globe,
                        &self.ui.locale.tr(message_id!("about-website")),
                    ) {
                        open_url = Some("https://occlutrace.ai");
                    }
                    if about_link_clicked(
                        ui,
                        ABOUT_ACTION_WIDTH,
                        AppIcon::Github,
                        &self.ui.locale.tr(message_id!("about-source")),
                    ) {
                        open_url = Some("https://github.com/occlutrace/OccluView");
                    }
                });
                ui.add_space(2.0);
                centered_about_row(ui, ABOUT_ACTION_WIDTH * 2.0 + ABOUT_ACTION_GAP, |ui| {
                    if about_link_clicked(
                        ui,
                        ABOUT_ACTION_WIDTH * 2.0 + ABOUT_ACTION_GAP,
                        AppIcon::Licenses,
                        &self.ui.locale.tr(message_id!("about-licenses")),
                    ) {
                        open_third_party = true;
                    }
                });
                ui.add_space(2.0);
                ui.add_space(2.0);
                centered_about_row(ui, ABOUT_FOOTER_WIDTH, |ui| {
                    ui.label(
                        egui::RichText::new(self.ui.locale.tr(message_id!("about-license-kind")))
                            .size(10.5)
                            .color(ui_theme::ThemeTokens::from_context(ctx).text_muted()),
                    );
                    ui.add_space(10.0);
                    if ui
                        .button(self.ui.locale.tr(message_id!("help-close")))
                        .clicked()
                    {
                        close = true;
                    }
                });
            },
        );

        if let Some(url) = open_url {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        if open_third_party {
            self.ui.information_dialog = InformationDialog::ThirdPartyNotices;
        } else if close || modal_response.should_close() {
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
    ui.vertical_centered(|ui| {
        if let Some(logo) = logo {
            ui.add(egui::Image::new((logo.id(), egui::vec2(48.0, 48.0))));
        }
        ui.label(
            egui::RichText::new(locale.tr(message_id!("about-title")))
                .size(19.0)
                .strong()
                .color(ui_theme::ThemeTokens::from_ui(ui).text()),
        );
        ui.label(
            egui::RichText::new(locale.tr(message_id!("about-tagline")))
                .size(12.0)
                .color(ui_theme::ThemeTokens::from_ui(ui).text_weak()),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(locale.text_with(
                message_id!("about-version"),
                Some(&crate::i18n::catalog::args(&[(
                    "version",
                    env!("CARGO_PKG_VERSION"),
                )])),
            ))
            .size(11.0)
            .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
        );
        if let Some(adapter) = graphics {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(locale.text_with(
                        message_id!("about-graphics"),
                        Some(&crate::i18n::catalog::args(&[("adapter", adapter)])),
                    ))
                    .size(10.5)
                    .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
                )
                .truncate(),
            );
        }
    });
}

const ABOUT_ACTION_WIDTH: f32 = 132.0;
const ABOUT_ACTION_GAP: f32 = 6.0;
const ABOUT_FOOTER_WIDTH: f32 = 146.0;
const ABOUT_ACTION_ROW_HEIGHT: f32 = 27.0;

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
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 27.0), egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            ui_theme::RADIUS_CONTROL,
            ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.08),
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            ui_theme::RADIUS_CONTROL,
            egui::Stroke::new(1.0_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    crate::ui::accessibility::link(&response, label, true);
    let ink = ui_theme::ThemeTokens::from_ui(ui).text();
    let font = egui::FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, ink);
    let icon_side = 14.0;
    let content_width = icon_side + 7.0 + galley.size().x;
    let content_left = rect.center().x - content_width * 0.5;
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(content_left + icon_side * 0.5, rect.center().y),
        egui::Vec2::splat(icon_side),
    );
    crate::ui::icons::paint(ui.painter(), icon_rect, icon, ui_theme::ThemeTokens::from_ui(ui).text_weak());
    ui.painter().galley(
        egui::pos2(
            icon_rect.right() + 7.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        ink,
    );
    response.clicked()
}
