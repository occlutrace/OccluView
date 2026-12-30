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

/// Each row as "label: count", the way the card reads it.
fn rows(lines: &[ReportLine]) -> Vec<String> {
    lines
        .iter()
        .map(|line| format!("{}: {}", line.label, line.count))
        .collect()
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
    let text = rows(&lines);
    assert_eq!(
        text,
        vec![
            "Welded duplicate vertices: 1,240",
            "Removed sliver faces: 86",
            "Removed duplicate faces: 12",
            "Fixed non-manifold edges: 3",
            "Removed debris parts: 4",
            "Closed pinholes: 12",
        ]
    );
    assert_eq!(lines[0].icon, LineIcon::Fixed);
    assert_eq!(lines[1].icon, LineIcon::Removed);
    assert_eq!(lines[5].icon, LineIcon::Closed);
}

#[test]
fn report_lines_keep_one_row_per_pass_at_a_count_of_one() {
    let report = RepairReport {
        welded_vertices: 1,
        split_nonmanifold_edges: 1,
        filled_holes: 1,
        removed_unreferenced_vertices: 1,
        ..RepairReport::default()
    };
    let lines = report_lines(&report, &english());
    let text = rows(&lines);
    assert_eq!(
        text,
        vec![
            "Welded duplicate vertices: 1",
            "Fixed non-manifold edges: 1",
            "Closed pinholes: 1",
            "Removed unused vertices: 1",
        ]
    );
}

#[test]
fn a_clean_report_produces_no_lines() {
    assert!(report_lines(&RepairReport::default(), &english()).is_empty());
}

#[test]
fn rims_left_alone_are_listed_apart_from_the_passes() {
    let report = RepairReport {
        welded_vertices: 1,
        open_rims_left: 2,
        ..RepairReport::default()
    };
    assert_eq!(
        rows(&report_lines(&report, &english())),
        vec!["Welded duplicate vertices: 1"]
    );
    assert_eq!(
        rows(&rim_lines(&report, &english())),
        vec!["Open rims left (scan boundary): 2"]
    );
}

#[test]
fn open_and_skipped_rim_rows_appear_only_when_there_is_one() {
    assert!(rim_lines(&RepairReport::default(), &english()).is_empty());
    let both = RepairReport {
        open_rims_left: 2,
        warnings: vec![MeshEditWarning::DegenerateGeometry],
        ..RepairReport::default()
    };
    assert_eq!(
        rows(&rim_lines(&both, &english())),
        vec![
            "Open rims left (scan boundary): 2",
            "Rims skipped (non-simple): 1",
        ]
    );
}

#[test]
fn repair_body_height_is_compact_for_short_reports_and_capped_for_long_ones() {
    let clean_height = repair_body_height(false, 0, 0);
    let short_height = repair_body_height(true, 2, 0);
    let long_height = repair_body_height(true, 100, 2);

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
        details
            .contains("Before: \u{2068}10,000\u{2069} vertices, \u{2068}20,000\u{2069} triangles"),
        "{details}"
    );
    assert!(
        details
            .contains("After:  \u{2068}8,760\u{2069} vertices, \u{2068}19,900\u{2069} triangles"),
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

#[test]
fn repair_body_height_covers_row_spacing() {
    // Each report row contains the 16 pt gutter icon, and the modal surface
    // separates consecutive rows by its 8 pt vertical item spacing. Six rows
    // therefore span at least 6 * 16 + 5 * 8 = 136 points, which still fits
    // inside the 230 pt body maximum.
    let required = 6.0 * metrics::REPAIR_GUTTER_ICON_PX + 5.0 * metrics::SPACE_M;
    let height = repair_body_height(true, 6, 0);
    assert!(
        height >= required,
        "six report rows span {required} pt but repair_body_height gave {height} pt"
    );
}
