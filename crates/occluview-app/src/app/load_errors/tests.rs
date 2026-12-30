use super::*;

/// Shift for half a gibibyte in bytes.
const HALF_GIBIBYTE_SHIFT: u32 = 29;
/// Estimated byte count of five half-gibibyte units.
const FIVE_HALF_GIB_BYTES: u64 = 5_u64 << HALF_GIBIBYTE_SHIFT;
/// Estimated byte count one byte above two gibibytes.
const JUST_OVER_TWO_GIB_BYTES: u64 = (2_u64 << GIBIBYTE_SHIFT) + 1;
/// Scene limit the summaries under test report.
const TWO_GIB_LIMIT_BYTES: u64 = 2_u64 << GIBIBYTE_SHIFT;
/// File size of three gibibytes in bytes.
const THREE_GIB_BYTES: u64 = 3_u64 << GIBIBYTE_SHIFT;

#[test]
fn memory_budget_failure_uses_the_localized_scene_limit_summary() {
    let error = Error::new(occluview_formats::FormatError::MemoryBudgetExceeded {
        estimated_bytes: FIVE_HALF_GIB_BYTES,
        limit: TWO_GIB_LIMIT_BYTES,
    })
    .context("upper.stl: format reader failed");
    assert!(
        error
            .downcast_ref::<occluview_formats::FormatError>()
            .is_some(),
        "the localized load message must retain the typed format error"
    );
    let locale = crate::i18n::LocaleManager::for_tests();

    let summary = load_failure_summary(&locale, LoadAction::Add, &error);
    let summary_without_directional_marks: String = summary
        .chars()
        .filter(|character| !matches!(*character, LEFT_TO_RIGHT_ISOLATE | POP_DIRECTIONAL_ISOLATE))
        .collect();
    assert!(
        summary_without_directional_marks.contains("2.5 GiB"),
        "estimate missing from {summary}"
    );
    assert!(
        summary_without_directional_marks.contains("2.0 GiB"),
        "limit missing from {summary}"
    );
    assert!(
        summary_without_directional_marks.contains("8 GB"),
        "the computer that opens it is missing from {summary}"
    );
    assert!(
        summary.contains("Close layers"),
        "recovery advice missing from {summary}"
    );

    let just_over_limit = Error::new(occluview_formats::FormatError::MemoryBudgetExceeded {
        estimated_bytes: JUST_OVER_TWO_GIB_BYTES,
        limit: TWO_GIB_LIMIT_BYTES,
    });
    let just_over_limit_summary = load_failure_summary(&locale, LoadAction::Open, &just_over_limit);
    let just_over_limit_without_directional_marks: String = just_over_limit_summary
        .chars()
        .filter(|character| !matches!(*character, LEFT_TO_RIGHT_ISOLATE | POP_DIRECTIONAL_ISOLATE))
        .collect();
    assert!(
        just_over_limit_without_directional_marks.contains("2.1 GiB"),
        "the rounded estimate must not read as the limit"
    );
}

#[test]
fn file_size_failure_labels_binary_bytes_as_gibibytes() {
    let error = Error::new(occluview_formats::FormatError::TooLarge {
        bytes: THREE_GIB_BYTES,
        limit: 1_u64 << GIBIBYTE_SHIFT,
    });
    let locale = crate::i18n::LocaleManager::for_tests();

    let summary = load_failure_summary(&locale, LoadAction::Open, &error);
    let summary_without_directional_marks: String = summary
        .chars()
        .filter(|character| !matches!(*character, LEFT_TO_RIGHT_ISOLATE | POP_DIRECTIONAL_ISOLATE))
        .collect();
    assert!(
        summary_without_directional_marks.contains("3.0 GiB"),
        "the measured file size is expressed in GiB: {summary}"
    );
    assert!(
        summary_without_directional_marks.contains("1 GiB"),
        "the file limit is expressed in GiB: {summary}"
    );
}

#[test]
fn a_failed_load_reaches_the_log_without_the_path_it_failed_on() {
    let path = PathBuf::from("/cases/sample-case/upper.stl");
    let error = anyhow::anyhow!("{}: {}", path.display(), "unexpected end of file");

    let logged = redact_paths_from_failure(&error, std::slice::from_ref(&path));

    assert!(
        !logged.contains("sample-case"),
        "the case name must not survive into the log: {logged}"
    );
    assert!(
        !logged.contains("/cases"),
        "no part of the path may survive: {logged}"
    );
    assert!(
        logged.contains("unexpected end of file"),
        "the line must keep the failure reason: {logged}"
    );
    assert!(
        logged.contains("<stl>"),
        "the format is what a reader needs instead of the name: {logged}"
    );
}

#[test]
fn a_path_that_prefixes_another_does_not_leave_its_tail_behind() {
    let folder = PathBuf::from("/cases/sample-case");
    let scan = folder.join("upper.stl");
    let error = anyhow::anyhow!("{}: {}", scan.display(), "unexpected end of file");

    let logged = redact_paths_from_failure(&error, &[folder, scan]);

    assert!(!logged.contains("sample-case"), "{logged}");
    assert!(!logged.contains("upper"), "{logged}");
    assert!(logged.contains("unexpected end of file"), "{logged}");
}

#[test]
fn an_extension_that_is_really_part_of_the_name_is_not_echoed_back() {
    let path = PathBuf::from("/cases/scan.sample-case");
    let error = anyhow::anyhow!("{}: {}", path.display(), "unsupported format");

    let logged = redact_paths_from_failure(&error, std::slice::from_ref(&path));

    assert!(!logged.to_lowercase().contains("sample-case"), "{logged}");
    assert!(logged.contains("<file>"), "{logged}");
}

#[test]
fn a_file_with_no_extension_is_still_redacted() {
    let path = PathBuf::from("/cases/sample-case/scan");
    let error = anyhow::anyhow!("{}: {}", path.display(), "unsupported format");

    let logged = redact_paths_from_failure(&error, std::slice::from_ref(&path));

    assert!(!logged.contains("sample-case"), "{logged}");
    assert!(logged.contains("<file>"), "{logged}");
}

#[test]
fn a_file_just_over_the_limit_rounds_up() {
    let limit = 1_u64 << GIBIBYTE_SHIFT;
    let error = Error::new(occluview_formats::FormatError::TooLarge {
        bytes: limit + 1,
        limit,
    });
    let locale = crate::i18n::LocaleManager::for_tests();

    let summary = load_failure_summary(&locale, LoadAction::Open, &error);
    let summary_without_directional_marks: String = summary
        .chars()
        .filter(|character| !matches!(*character, LEFT_TO_RIGHT_ISOLATE | POP_DIRECTIONAL_ISOLATE))
        .collect();

    assert!(
        summary_without_directional_marks.contains("1.1 GiB"),
        "one byte above the limit must not display as the limit: {summary}"
    );
}

#[test]
fn a_failed_open_names_the_file_and_one_short_reason() {
    let locale = crate::i18n::LocaleManager::for_tests();
    let error = Error::new(occluview_formats::FormatError::Truncated {
        format: "STL",
        expected: 134,
        got: 84,
    })
    .context("upper.stl: format reader failed");

    let dialog = load_error_dialog(
        &locale,
        LoadAction::Open,
        &error,
        &[PathBuf::from("/cases/sample-case/upper.stl")],
    );

    assert_eq!(dialog.summary, "upper.stl\nThe file is incomplete");
}
