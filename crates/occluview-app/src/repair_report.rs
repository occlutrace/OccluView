//! Post-repair report card: presentation only; numbers come from [`RepairReport`].

use eframe::egui;
use occluview_mesh_edit::RepairReport;

use crate::i18n::LocaleManager;
use crate::ui::format::push_line;
use crate::ui::icons::AppIcon;
use crate::ui::modal_surface::{DialogSpec, show_dialog};
use crate::ui::theme::{self, ThemeTokens, metrics};

/// Number of repair passes listed in the report.
const REPAIR_PASS_COUNT: usize = 10;

/// Number of detail rows copied for the repair report.
const REPAIR_COPY_ROW_COUNT: usize = 13;

/// Gutter glyph for a report line: removal, closed rim, or neutral fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineIcon {
    Removed,
    Closed,
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReportLine {
    icon: LineIcon,
    text: String,
}

/// One line per non-zero pass, in pipeline order; a clean report yields none.
#[must_use]
fn report_lines(report: &RepairReport, locale: &LocaleManager) -> Vec<ReportLine> {
    let number_format = locale.number_format();
    let passes: [(LineIcon, usize, crate::i18n::MessageId); REPAIR_PASS_COUNT] = [
        (
            LineIcon::Fixed,
            report.welded_vertices,
            crate::i18n::message_id!("repair-line-welded"),
        ),
        (
            LineIcon::Removed,
            report.removed_degenerate_triangles,
            crate::i18n::message_id!("repair-line-slivers"),
        ),
        (
            LineIcon::Removed,
            report.removed_duplicate_triangles,
            crate::i18n::message_id!("repair-line-duplicate-faces"),
        ),
        (
            LineIcon::Fixed,
            report.split_nonmanifold_edges,
            crate::i18n::message_id!("repair-line-nonmanifold"),
        ),
        (
            LineIcon::Fixed,
            report.split_bowtie_vertices,
            crate::i18n::message_id!("repair-line-bowtie"),
        ),
        (
            LineIcon::Fixed,
            report.reoriented_triangles,
            crate::i18n::message_id!("repair-line-reoriented"),
        ),
        (
            LineIcon::Fixed,
            report.flipped_components,
            crate::i18n::message_id!("repair-line-flipped"),
        ),
        (
            LineIcon::Removed,
            report.removed_debris_components,
            crate::i18n::message_id!("repair-line-debris"),
        ),
        (
            LineIcon::Closed,
            report.filled_holes,
            crate::i18n::message_id!("repair-line-pinholes"),
        ),
        (
            LineIcon::Removed,
            report.removed_unreferenced_vertices,
            crate::i18n::message_id!("repair-line-unused"),
        ),
    ];
    passes
        .into_iter()
        .filter(|&(_, count, _)| count > 0)
        .map(|(icon, count, key)| ReportLine {
            icon,
            text: locale.tr_plural(
                key,
                &[("grouped", &number_format.grouped(count))],
                &[("count", count)],
            ),
        })
        .collect()
}

/// Informational line for rims left open; `None` when there are none.
#[must_use]
fn open_rims_line(report: &RepairReport, locale: &LocaleManager) -> Option<String> {
    let rims = report.open_rims_left;
    (rims > 0).then(|| {
        locale.tr_plural(
            crate::i18n::message_id!("repair-open-rims"),
            &[("grouped", &locale.number_format().grouped(rims))],
            &[("count", rims)],
        )
    })
}

/// Informational line for rims the fill refused; `None` when there are none.
#[must_use]
fn skipped_rims_line(report: &RepairReport, locale: &LocaleManager) -> Option<String> {
    let count = report.warnings.len();
    (count > 0).then(|| {
        locale.tr_plural(
            crate::i18n::message_id!("repair-skipped-rims"),
            &[("grouped", &locale.number_format().grouped(count))],
            &[("count", count)],
        )
    })
}

#[must_use]
fn copy_detail_rows(
    report: &RepairReport,
) -> [(crate::i18n::MessageId, usize); REPAIR_COPY_ROW_COUNT] {
    [
        (
            crate::i18n::message_id!("repair-copy-welded"),
            report.welded_vertices,
        ),
        (
            crate::i18n::message_id!("repair-copy-slivers"),
            report.removed_degenerate_triangles,
        ),
        (
            crate::i18n::message_id!("repair-copy-duplicate-faces"),
            report.removed_duplicate_triangles,
        ),
        (
            crate::i18n::message_id!("repair-copy-nonmanifold"),
            report.split_nonmanifold_edges,
        ),
        (
            crate::i18n::message_id!("repair-copy-bowtie"),
            report.split_bowtie_vertices,
        ),
        (
            crate::i18n::message_id!("repair-copy-reoriented"),
            report.reoriented_triangles,
        ),
        (
            crate::i18n::message_id!("repair-copy-flipped"),
            report.flipped_components,
        ),
        (
            crate::i18n::message_id!("repair-copy-debris"),
            report.removed_debris_components,
        ),
        (
            crate::i18n::message_id!("repair-copy-debris-faces"),
            report.removed_debris_triangles,
        ),
        (
            crate::i18n::message_id!("repair-copy-pinholes"),
            report.filled_holes,
        ),
        (
            crate::i18n::message_id!("repair-copy-unused"),
            report.removed_unreferenced_vertices,
        ),
        (
            crate::i18n::message_id!("repair-copy-open-rims"),
            report.open_rims_left,
        ),
        (
            crate::i18n::message_id!("repair-copy-skipped-rims"),
            report.warnings.len(),
        ),
    ]
}

fn push_copy_header(
    out: &mut String,
    layer_label: &str,
    report: &RepairReport,
    locale: &LocaleManager,
) {
    let number_format = locale.number_format();
    push_line(
        out,
        format_args!(
            "{}",
            locale.tr_with(
                crate::i18n::message_id!("repair-copy-title"),
                &[("layer", layer_label)],
            )
        ),
    );
    out.push('\n');
    push_line(
        out,
        format_args!(
            "{}",
            locale.tr_with(
                crate::i18n::message_id!("repair-copy-before"),
                &[
                    ("vertices", &number_format.grouped(report.input_vertices)),
                    ("triangles", &number_format.grouped(report.input_triangles)),
                ],
            )
        ),
    );
    push_line(
        out,
        format_args!(
            "{}",
            locale.tr_with(
                crate::i18n::message_id!("repair-copy-after"),
                &[
                    ("vertices", &number_format.grouped(report.output_vertices)),
                    ("triangles", &number_format.grouped(report.output_triangles)),
                ],
            )
        ),
    );
    out.push('\n');
}

#[must_use]
fn copy_details(layer_label: &str, report: &RepairReport, locale: &LocaleManager) -> String {
    let number_format = locale.number_format();
    let mut out = String::new();
    push_copy_header(&mut out, layer_label, report, locale);
    let rows = copy_detail_rows(report);
    let labels: Vec<String> = rows.iter().map(|(key, _)| locale.tr(*key)).collect();
    // Pad by characters, not bytes: the labels are translated.
    let width = labels
        .iter()
        .map(|label| label.chars().count())
        .max()
        .unwrap_or(0);
    for (label, (_, count)) in labels.iter().zip(rows) {
        push_line(
            &mut out,
            format_args!("{label:<width$}  {}", number_format.grouped(count)),
        );
    }
    out
}

struct Card {
    layer_label: String,
    report: RepairReport,
}

struct RepairCardContent {
    changed: bool,
    layer_label: String,
    lines: Vec<ReportLine>,
    open_rims: Option<String>,
    skipped: Option<String>,
    details: String,
    body_height: f32,
}

impl RepairCardContent {
    fn from_card(card: &Card, locale: &LocaleManager) -> Self {
        let changed = card.report.changed_content();
        let lines = if changed {
            report_lines(&card.report, locale)
        } else {
            Vec::new()
        };
        let open_rims = open_rims_line(&card.report, locale);
        let skipped = skipped_rims_line(&card.report, locale);
        let details = copy_details(&card.layer_label, &card.report, locale);
        let body_height =
            repair_body_height(changed, lines.len(), open_rims.is_some(), skipped.is_some());
        Self {
            changed,
            layer_label: card.layer_label.clone(),
            lines,
            open_rims,
            skipped,
            details,
            body_height,
        }
    }
}

#[derive(Default)]
pub(crate) struct RepairReportDialog {
    card: Option<Card>,
}

const REPAIR_MODAL_ID: &str = "repair_report_card";

const REPAIR_MODAL_DEFAULT_SIZE: egui::Vec2 = egui::vec2(440.0, 320.0);

/// Width of the repair report modal content in points.
const REPAIR_MODAL_CONTENT_WIDTH: f32 = 400.0;

/// Row height of the repair report modal body in points.
const REPAIR_MODAL_BODY_ROW_HEIGHT: f32 = metrics::REPAIR_GUTTER_ICON_PX + metrics::SPACE_M;

/// Minimum height of the repair report modal body in points.
const REPAIR_MODAL_BODY_MIN_HEIGHT: f32 = 42.0;

/// Maximum height of the repair report modal body in points.
const REPAIR_MODAL_BODY_MAX_HEIGHT: f32 = 230.0;

fn show_repair_modal<T>(
    ctx: &egui::Context,
    locale: &LocaleManager,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    let title = locale.tr(crate::i18n::message_id!("repair-title"));
    show_dialog(
        ctx,
        egui::Id::new(REPAIR_MODAL_ID),
        REPAIR_MODAL_DEFAULT_SIZE,
        DialogSpec {
            title: &title,
            icon: Some(AppIcon::Repair),
            close_label,
        },
        add_contents,
    )
}

fn repair_body_height(
    changed: bool,
    report_line_count: usize,
    has_open_rim: bool,
    has_skipped_rim: bool,
) -> f32 {
    let main_rows = if changed { report_line_count } else { 1 };
    let info_rows = usize::from(has_open_rim) + usize::from(has_skipped_rim);
    let info_gap = if info_rows > 0 { metrics::SPACE_S } else { 0.0 };
    let row_height =
        (0..main_rows + info_rows).fold(0.0, |height, _| height + REPAIR_MODAL_BODY_ROW_HEIGHT);
    (row_height + info_gap).clamp(REPAIR_MODAL_BODY_MIN_HEIGHT, REPAIR_MODAL_BODY_MAX_HEIGHT)
}

impl RepairReportDialog {
    /// Show the card for `report` on `layer_label`.
    pub(crate) fn present(&mut self, layer_label: &str, report: RepairReport) {
        self.card = Some(Card {
            layer_label: layer_label.to_owned(),
            report,
        });
    }

    pub(crate) fn close(&mut self) {
        self.card = None;
    }

    #[must_use]
    pub(crate) const fn is_open(&self) -> bool {
        self.card.is_some()
    }

    #[cfg(test)]
    fn showing_clean(&self) -> Option<bool> {
        self.card
            .as_ref()
            .map(|card| !card.report.changed_content())
    }

    /// Draw the card if open; closing clears it.
    pub(crate) fn ui(&mut self, ctx: &egui::Context, locale: &LocaleManager) {
        let Some(card) = self.card.as_ref() else {
            return;
        };
        let content = RepairCardContent::from_card(card, locale);
        let tokens = ThemeTokens::from_context(ctx);

        let mut close_clicked = false;

        let close_label = locale.tr(crate::i18n::message_id!("help-close"));
        let modal_response = show_repair_modal(ctx, locale, &close_label, |ui| {
            close_clicked = show_repair_card(ui, &content, locale, tokens);
        });

        if close_clicked || modal_response.should_close() {
            self.close();
        }
    }
}

fn show_repair_card(
    ui: &mut egui::Ui,
    content: &RepairCardContent,
    locale: &LocaleManager,
    tokens: ThemeTokens,
) -> bool {
    ui.set_width(REPAIR_MODAL_CONTENT_WIDTH.min(ui.available_width()));
    show_repair_card_header(ui, content);
    ui.add_space(metrics::WINDOW_GROUP_GAP_PX);
    show_repair_card_body(ui, content, locale, tokens);
    ui.add_space(metrics::WINDOW_GROUP_GAP_PX);
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            if theme::quiet_button(
                ui,
                &locale.tr(crate::i18n::message_id!("error-copy-details")),
                true,
            )
            .clicked()
            {
                ui.ctx().copy_text(content.details.clone());
            }
            let mut close_clicked = false;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::primary_action_button(
                    ui,
                    &locale.tr(crate::i18n::message_id!("help-close")),
                    true,
                )
                .clicked()
                {
                    close_clicked = true;
                }
            });
            close_clicked
        },
    )
    .inner
}

fn show_repair_card_header(ui: &mut egui::Ui, content: &RepairCardContent) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(&content.layer_label)
                .size(metrics::WINDOW_SECONDARY_PX)
                .color(ThemeTokens::from_ui(ui).text_weak()),
        )
        .wrap(),
    )
    .on_hover_text(&content.layer_label);
}

fn show_repair_card_body(
    ui: &mut egui::Ui,
    content: &RepairCardContent,
    locale: &LocaleManager,
    tokens: ThemeTokens,
) {
    // A bare ScrollArea can inherit the modal's unconstrained height while sizing.
    let body_width = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(body_width, content.body_height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("repair-report-body")
                .max_height(content.body_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if content.changed {
                        for line in &content.lines {
                            line_row(ui, line.icon, &line.text, tokens);
                        }
                    } else {
                        ui.horizontal(|ui| {
                            gutter_icon(ui, LineIcon::Fixed, tokens);
                            ui.label(
                                egui::RichText::new(
                                    locale.tr(crate::i18n::message_id!("repair-clean-headline")),
                                )
                                .color(tokens.text()),
                            );
                        });
                    }

                    if content.open_rims.is_some() || content.skipped.is_some() {
                        ui.add_space(metrics::SPACE_S);
                        for info in [content.open_rims.as_ref(), content.skipped.as_ref()]
                            .into_iter()
                            .flatten()
                        {
                            ui.label(
                                egui::RichText::new(info)
                                    .size(metrics::FONT_SMALL_PX)
                                    .color(tokens.text_weak()),
                            );
                        }
                    }
                });
        },
    );
}

fn line_row(ui: &mut egui::Ui, icon: LineIcon, text: &str, tokens: ThemeTokens) {
    ui.horizontal(|ui| {
        gutter_icon(ui, icon, tokens);
        ui.label(egui::RichText::new(text).color(tokens.text()));
    });
}

fn gutter_icon(ui: &mut egui::Ui, icon: LineIcon, tokens: ThemeTokens) {
    let (rect, _) = ui.allocate_exact_size(
        egui::Vec2::splat(metrics::REPAIR_GUTTER_ICON_PX),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    match icon {
        LineIcon::Removed => {
            crate::ui::icons::paint(painter, rect, AppIcon::Delete, tokens.text_weak());
        }
        LineIcon::Closed => {
            crate::ui::icons::paint(painter, rect, AppIcon::CloseHoles, tokens.text_weak());
        }
        LineIcon::Fixed => {
            crate::ui::icons::paint(painter, rect, AppIcon::Check, tokens.accent());
        }
    }
}

#[cfg(test)]
mod tests;
