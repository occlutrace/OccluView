//! Post-repair report card: presentation only; numbers come from [`RepairReport`].

use eframe::egui;
use occluview_mesh_edit::RepairReport;

use crate::i18n::LocaleManager;
use crate::ui::format::push_line;
use crate::ui::icons::AppIcon;
use crate::ui::modal_surface::show_information_modal;
use crate::ui::theme::{ThemeTokens, metrics};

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
const REPAIR_MODAL_BODY_ROW_HEIGHT: f32 = 22.0;

/// Minimum height of the repair report modal body in points.
const REPAIR_MODAL_BODY_MIN_HEIGHT: f32 = 42.0;

/// Maximum height of the repair report modal body in points.
const REPAIR_MODAL_BODY_MAX_HEIGHT: f32 = 230.0;

fn show_repair_modal<T>(
    ctx: &egui::Context,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    show_information_modal(
        ctx,
        egui::Id::new(REPAIR_MODAL_ID),
        REPAIR_MODAL_DEFAULT_SIZE,
        close_label,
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
        let modal_response = show_repair_modal(ctx, &close_label, |ui| {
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
    show_repair_card_header(ui, content, locale, tokens);
    ui.add_space(metrics::SPACE_M);
    ui.separator();
    ui.add_space(metrics::SPACE_S);
    show_repair_card_body(ui, content, locale, tokens);
    ui.add_space(metrics::SPACE_M);
    ui.separator();
    ui.add_space(metrics::SPACE_S);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let close_clicked = ui
            .button(locale.tr(crate::i18n::message_id!("help-close")))
            .clicked();
        if ui
            .button(locale.tr(crate::i18n::message_id!("error-copy-details")))
            .clicked()
        {
            ui.ctx().copy_text(content.details.clone());
        }
        close_clicked
    })
    .inner
}

fn show_repair_card_header(
    ui: &mut egui::Ui,
    content: &RepairCardContent,
    locale: &LocaleManager,
    tokens: ThemeTokens,
) {
    ui.horizontal(|ui| {
        gutter_icon(ui, LineIcon::Fixed, tokens);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(locale.tr(crate::i18n::message_id!("repair-title")))
                    .size(metrics::FONT_TITLE_PX)
                    .strong()
                    .color(tokens.text()),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&content.layer_label)
                        .size(metrics::FONT_SMALL_PX)
                        .color(tokens.text_weak()),
                )
                .truncate(),
            )
            .on_hover_text(&content.layer_label);
        });
    });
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
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "Repair report tests unwrap fixed fixture setup and expected output."
    )]
    use super::*;
    use occluview_mesh_edit::MeshEditWarning;

    fn english() -> LocaleManager {
        LocaleManager::for_tests()
    }

    fn russian() -> LocaleManager {
        use crate::i18n::preference::UiLanguagePreference;
        let mut manager = LocaleManager::for_tests();
        manager.set_preference(UiLanguagePreference::Explicit("ru"));
        manager
    }

    #[test]
    fn repair_card_wireframes_for_visual_review() {
        #![allow(
            clippy::expect_used,
            reason = "Repair card wireframes assert fixed fixture setup."
        )]
        use crate::i18n::catalog::EMBEDDED_TAGS;
        use crate::i18n::preference::UiLanguagePreference;

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        for tag in EMBEDDED_TAGS {
            let ctx = egui::Context::default();
            let mut manager = LocaleManager::for_tests();
            if *tag != "en" {
                manager.set_preference(UiLanguagePreference::Explicit(tag));
            }
            for (variant, report) in [
                ("repaired", multi_report()),
                ("clean", RepairReport::default()),
            ] {
                let mut dialog = RepairReportDialog::default();
                dialog.present("scan.stl", report);
                for _ in 0..2 {
                    let input = egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    };
                    ctx.run_ui(input, |ui| {
                        dialog.ui(ui.ctx(), &manager);
                    })
                    .drop_without_applying_deltas();
                }
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| {
                    dialog.ui(ui.ctx(), &manager);
                });
                let path = crate::dev::wireframes::save_shot_with_texts(
                    &format!("repair-{variant}-{tag}"),
                    &ctx,
                    output,
                    800,
                    600,
                );
                assert!(path.is_file(), "shot missing: {}", path.display());
            }
        }
    }

    fn multi_report() -> RepairReport {
        RepairReport {
            input_vertices: 10_000,
            input_triangles: 20_000,
            output_vertices: 8_760,
            output_triangles: 19_900,
            welded_vertices: 1_240,
            removed_degenerate_triangles: 86,
            removed_duplicate_triangles: 12,
            split_nonmanifold_edges: 3,
            filled_holes: 12,
            removed_debris_components: 4,
            removed_debris_triangles: 40,
            open_rims_left: 2,
            ..RepairReport::default()
        }
    }

    #[test]
    fn report_lines_suppress_zeros_and_group_digits() {
        let lines = report_lines(&multi_report(), &english());
        let text: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            text,
            vec![
                "Welded \u{2068}1,240\u{2069} duplicate vertices",
                "Removed \u{2068}86\u{2069} sliver faces",
                "Removed \u{2068}12\u{2069} duplicate faces",
                "Fixed \u{2068}3\u{2069} non-manifold edges",
                "Removed \u{2068}4\u{2069} debris parts",
                "Closed \u{2068}12\u{2069} pinholes",
            ]
        );
        assert_eq!(lines[0].icon, LineIcon::Fixed);
        assert_eq!(lines[1].icon, LineIcon::Removed);
        assert_eq!(lines[5].icon, LineIcon::Closed);
    }

    #[test]
    fn report_lines_use_singular_nouns_for_a_count_of_one() {
        let report = RepairReport {
            welded_vertices: 1,
            split_nonmanifold_edges: 1,
            filled_holes: 1,
            removed_unreferenced_vertices: 1,
            ..RepairReport::default()
        };
        let lines = report_lines(&report, &english());
        let text: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            text,
            vec![
                "Welded \u{2068}1\u{2069} duplicate vertex",
                "Fixed \u{2068}1\u{2069} non-manifold edge",
                "Closed \u{2068}1\u{2069} pinhole",
                "Removed \u{2068}1\u{2069} unused vertex",
            ]
        );
    }

    #[test]
    fn a_clean_report_produces_no_lines() {
        assert!(report_lines(&RepairReport::default(), &english()).is_empty());
    }

    #[test]
    fn russian_lines_use_paucal_and_plural_forms() {
        let report = RepairReport {
            welded_vertices: 1,
            removed_degenerate_triangles: 3,
            filled_holes: 5,
            open_rims_left: 2,
            ..RepairReport::default()
        };
        let lines = report_lines(&report, &russian());
        let text: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            text,
            vec![
                "Сварена \u{2068}1\u{2069} дублирующаяся вершина",
                "Удалены \u{2068}3\u{2069} тонкие грани",
                "Закрыто \u{2068}5\u{2069} точечных отверстий",
            ]
        );
        assert_eq!(
            open_rims_line(&report, &russian()).as_deref(),
            Some("Остались \u{2068}2\u{2069} открытые кромки (граница скана)")
        );
    }

    #[test]
    fn open_and_skipped_rim_lines_handle_plurality_and_absence() {
        assert_eq!(open_rims_line(&RepairReport::default(), &english()), None);
        let one = RepairReport {
            open_rims_left: 1,
            ..RepairReport::default()
        };
        assert_eq!(
            open_rims_line(&one, &english()).as_deref(),
            Some("\u{2068}1\u{2069} open rim left (scan boundary)")
        );
        let many = RepairReport {
            open_rims_left: 2,
            ..RepairReport::default()
        };
        assert_eq!(
            open_rims_line(&many, &english()).as_deref(),
            Some("\u{2068}2\u{2069} open rims left (scan boundary)")
        );

        assert_eq!(
            skipped_rims_line(&RepairReport::default(), &english()),
            None
        );
        let warned = RepairReport {
            warnings: vec![MeshEditWarning::DegenerateGeometry],
            ..RepairReport::default()
        };
        assert_eq!(
            skipped_rims_line(&warned, &english()).as_deref(),
            Some("\u{2068}1\u{2069} rim could not be filled (non-simple)")
        );
    }

    #[test]
    fn repair_body_height_is_compact_for_short_reports_and_capped_for_long_ones() {
        let clean_height = repair_body_height(false, 0, false, false);
        let short_height = repair_body_height(true, 2, false, false);
        let long_height = repair_body_height(true, 100, true, true);

        assert!((clean_height - REPAIR_MODAL_BODY_MIN_HEIGHT).abs() < f32::EPSILON);
        assert!(short_height < REPAIR_MODAL_BODY_MAX_HEIGHT);
        assert!((long_height - REPAIR_MODAL_BODY_MAX_HEIGHT).abs() < f32::EPSILON);
    }

    #[test]
    fn copy_details_dumps_before_after_and_every_pass_including_zeros() {
        let details = copy_details("scan.stl", &multi_report(), &english());
        assert!(
            details.contains("Repair report — \u{2068}scan.stl\u{2069}"),
            "{details}"
        );
        assert!(
            details.contains(
                "Before: \u{2068}10,000\u{2069} vertices, \u{2068}20,000\u{2069} triangles"
            ),
            "{details}"
        );
        assert!(
            details.contains(
                "After:  \u{2068}8,760\u{2069} vertices, \u{2068}19,900\u{2069} triangles"
            ),
            "{details}"
        );
        assert!(details.contains("Reoriented triangles"));
        assert!(details.contains("Split bowtie vertices"));
        assert!(details.lines().any(|line| line.trim_end().ends_with(" 0")));
        assert!(details.contains("Removed debris faces"));
    }

    #[test]
    fn copy_details_reaches_the_clipboard_in_the_active_language() {
        let details = copy_details("scan.stl", &multi_report(), &russian());
        assert!(
            details.contains("Отчёт о ремонте — \u{2068}scan.stl\u{2069}"),
            "{details}"
        );
        assert!(
            details.contains("Дублирующиеся вершины сварены"),
            "{details}"
        );
        assert!(!details.contains("Welded duplicate vertices"), "{details}");
        assert!(details.contains("10\u{00A0}000"), "{details}");
    }

    fn rendered_text_center(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        fn find(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
                _ => None,
            }
        }
        output
            .shapes
            .iter()
            .find_map(|clipped| find(&clipped.shape, label))
    }

    #[test]
    fn repair_card_copy_button_sends_the_localized_report_to_the_clipboard() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let locale = russian();
        let copy_label = locale.tr(crate::i18n::message_id!("error-copy-details"));
        let expected = copy_details("scan.stl", &multi_report(), &locale);
        let mut dialog = RepairReportDialog::default();
        dialog.present("scan.stl", multi_report());

        let mut frame = |events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| dialog.ui(ui.ctx(), &locale),
            )
        };
        frame(Vec::new()).drop_without_applying_deltas();
        let output = frame(Vec::new());
        let position =
            rendered_text_center(&output, &copy_label).expect("copy button text should render");
        output.drop_without_applying_deltas();

        let press = frame(vec![
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let release = frame(vec![
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let copied = press
            .platform_output
            .commands
            .iter()
            .chain(release.platform_output.commands.iter())
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.as_str()),
                _ => None,
            });
        assert_eq!(copied, Some(expected.as_str()));
        assert!(dialog.is_open(), "copying must not dismiss the report");
        press.drop_without_applying_deltas();
        release.drop_without_applying_deltas();
    }

    #[test]
    fn dialog_opens_on_repair_opens_clean_and_closes() {
        let ctx = egui::Context::default();
        let mut dialog = RepairReportDialog::default();
        assert!(!dialog.is_open());
        assert_eq!(dialog.showing_clean(), None);

        dialog.present("scan.stl", multi_report());
        assert!(dialog.is_open());
        assert_eq!(dialog.showing_clean(), Some(false));
        ctx.run_ui(egui::RawInput::default(), |ui| {
            dialog.ui(ui.ctx(), &english());
        })
        .drop_without_applying_deltas();
        assert!(dialog.is_open());

        dialog.present("scan.stl", RepairReport::default());
        assert_eq!(dialog.showing_clean(), Some(true));
        ctx.run_ui(egui::RawInput::default(), |ui| {
            dialog.ui(ui.ctx(), &english());
        })
        .drop_without_applying_deltas();
        assert!(dialog.is_open());

        dialog.close();
        assert!(!dialog.is_open());
        ctx.run_ui(egui::RawInput::default(), |ui| {
            dialog.ui(ui.ctx(), &english());
        })
        .drop_without_applying_deltas();
        assert!(!dialog.is_open());
    }

    #[test]
    fn repair_report_is_centered_and_bounded_like_the_other_information_modals() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut dialog = RepairReportDialog::default();
        dialog.present("very-long-dental-scan-layer-name.stl", multi_report());

        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| dialog.ui(ui.ctx(), &english()),
        )
        .drop_without_applying_deltas();
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| dialog.ui(ui.ctx(), &english()),
        )
        .drop_without_applying_deltas();
        let rect = ctx.memory(|memory| memory.area_rect(egui::Id::new(REPAIR_MODAL_ID)));
        assert!(rect.is_some(), "Repair Mesh report should render an area");
        let Some(rect) = rect else {
            panic!("required test setup or expected result was missing");
        };
        assert!(
            screen.contains_rect(rect),
            "report modal {rect:?} escaped the screen {screen:?}"
        );
        assert!(
            (rect.center().x - screen.center().x).abs() < 1.0
                && (rect.center().y - screen.center().y).abs() < 1.0,
            "report modal {rect:?} should be centered in {screen:?}"
        );
        assert!(
            rect.width() <= 480.0,
            "report modal spread too wide: {}",
            rect.width()
        );
        assert!(
            rect.height() <= 440.0,
            "report modal spread too tall: {}",
            rect.height()
        );
    }
}
