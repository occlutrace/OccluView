//! Load failure dialogs and log redaction; crash-log text replaces input paths with
//! their format tag.

use std::path::PathBuf;

use anyhow::Error;

use super::{AppErrorAction, AppErrorDialog};

const BYTES_PER_GIBIBYTE: f64 = 1_073_741_824.0;

/// Bit shift used to convert bytes to whole gibibytes for display.
const GIBIBYTE_SHIFT: u32 = 30;
/// Decimal scale used to round displayed gibibyte values up to one decimal.
const GIBIBYTE_ROUNDING_SCALE: f64 = 10.0;
/// Start of a left-to-right Unicode isolate used in localized summaries.
#[cfg(test)]
const LEFT_TO_RIGHT_ISOLATE: char = '\u{2068}';
/// Pop character ending a Unicode isolate used in localized summaries.
#[cfg(test)]
const POP_DIRECTIONAL_ISOLATE: char = '\u{2069}';

/// The user action a failed load belongs to; selects the title and summary wording.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadAction {
    Open,
    Add,
}

impl LoadAction {
    fn failed_heading_key(self) -> crate::i18n::MessageId {
        match self {
            LoadAction::Open => crate::i18n::message_id!("load-error-open-failed"),
            LoadAction::Add => crate::i18n::message_id!("load-error-add-failed"),
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Byte counts above 2^53 lose precision only in the displayed GiB value."
)]
fn gibibytes(bytes: u64) -> f64 {
    bytes as f64 / BYTES_PER_GIBIBYTE
}

/// Localized GiB summary for a file above the import limit.
fn too_large_summary(locale: &crate::i18n::LocaleManager, error: &Error) -> Option<String> {
    let occluview_formats::FormatError::TooLarge { bytes, limit } =
        error.downcast_ref::<occluview_formats::FormatError>()?
    else {
        return None;
    };
    Some(locale.tr_with(
        crate::i18n::message_id!("load-file-too-large"),
        &[
            (
                "size",
                &locale.number_format().decimal(gibibytes(*bytes), 1),
            ),
            ("limit", &format!("{}", *limit >> GIBIBYTE_SHIFT)),
        ],
    ))
}

/// Dialog for a failed open or add; `details` keeps the verbatim payload for support.
pub(super) fn load_error_dialog(
    locale: &crate::i18n::LocaleManager,
    action: LoadAction,
    error: &Error,
    paths: &[PathBuf],
) -> AppErrorDialog {
    let title = locale.tr(match action {
        LoadAction::Add => crate::i18n::message_id!("error-add-title"),
        LoadAction::Open => crate::i18n::message_id!("error-open-title"),
    });
    let summary = load_failure_summary(locale, action, error);
    let files = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    AppErrorDialog {
        title,
        summary,
        details: format!(
            "{}\n\n{}\n{files}\n\n{}\n{error:#}",
            locale.tr(action.failed_heading_key()),
            locale.tr(crate::i18n::message_id!("detail-files-label")),
            locale.tr(crate::i18n::message_id!("detail-error-label")),
        ),
        action: AppErrorAction::None,
    }
}

/// Replace identifying file paths in a load failure before it reaches the crash log.
pub(super) fn redact_paths_from_failure(error: &Error, paths: &[PathBuf]) -> String {
    let mut text = format!("{error:#}");
    let mut rendered: Vec<(String, &PathBuf)> = paths
        .iter()
        .map(|path| (path.display().to_string(), path))
        .filter(|(path, _)| !path.is_empty())
        .collect();
    rendered.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
    for (path_text, path) in rendered {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|extension| occluview_formats::V1_OPEN_EXTENSIONS.contains(&extension.as_str()))
            .unwrap_or_else(|| "file".to_owned());
        text = text.replace(&path_text, &format!("<{extension}>"));
    }
    text
}

/// Localized one-line summary for a failed load; budget and too-large failures get dedicated text.
pub(super) fn load_failure_summary(
    locale: &crate::i18n::LocaleManager,
    action: LoadAction,
    error: &Error,
) -> String {
    if let Some(summary) = memory_budget_summary(locale, error) {
        return summary;
    }
    if let Some(summary) = too_large_summary(locale, error) {
        return summary;
    }
    if action == LoadAction::Add {
        locale.tr_with(
            crate::i18n::message_id!("load-action-failed-add"),
            &[("detail", &format!("{error:#}"))],
        )
    } else {
        locale.tr_with(
            crate::i18n::message_id!("load-action-failed-open"),
            &[("detail", &format!("{error:#}"))],
        )
    }
}

fn memory_budget_summary(locale: &crate::i18n::LocaleManager, error: &Error) -> Option<String> {
    let occluview_formats::FormatError::MemoryBudgetExceeded {
        estimated_bytes,
        limit,
    } = error.downcast_ref::<occluview_formats::FormatError>()?
    else {
        return None;
    };
    // Round up so a value above the limit can never display as the limit.
    let size_gib =
        (gibibytes(*estimated_bytes) * GIBIBYTE_ROUNDING_SCALE).ceil() / GIBIBYTE_ROUNDING_SCALE;
    Some(locale.tr_with(
        crate::i18n::message_id!("load-memory-budget-exceeded"),
        &[
            ("size", &locale.number_format().decimal(size_gib, 1)),
            (
                "limit",
                &locale.number_format().decimal(gibibytes(*limit), 1),
            ),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shift for half a gibibyte in bytes.
    const HALF_GIBIBYTE_SHIFT: u32 = 29;
    /// Estimated byte count of five half-gibibyte units.
    const FIVE_HALF_GIB_BYTES: u64 = 5_u64 << HALF_GIBIBYTE_SHIFT;
    /// Estimated byte count one byte above two gibibytes.
    const JUST_OVER_TWO_GIB_BYTES: u64 = (2_u64 << GIBIBYTE_SHIFT) + 1;
    /// File size of three gibibytes in bytes.
    const THREE_GIB_BYTES: u64 = 3_u64 << GIBIBYTE_SHIFT;

    #[test]
    fn memory_budget_failure_uses_the_localized_scene_limit_summary() {
        let error = Error::new(occluview_formats::FormatError::MemoryBudgetExceeded {
            estimated_bytes: FIVE_HALF_GIB_BYTES,
            limit: occluview_formats::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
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
            .filter(|character| {
                !matches!(*character, LEFT_TO_RIGHT_ISOLATE | POP_DIRECTIONAL_ISOLATE)
            })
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
            summary.contains("Close layers"),
            "recovery advice missing from {summary}"
        );

        let just_over_limit = Error::new(occluview_formats::FormatError::MemoryBudgetExceeded {
            estimated_bytes: JUST_OVER_TWO_GIB_BYTES,
            limit: occluview_formats::SCENE_IMPORT_MEMORY_BUDGET_BYTES,
        });
        let just_over_limit_summary =
            load_failure_summary(&locale, LoadAction::Open, &just_over_limit);
        let just_over_limit_without_directional_marks: String = just_over_limit_summary
            .chars()
            .filter(|character| {
                !matches!(*character, LEFT_TO_RIGHT_ISOLATE | POP_DIRECTIONAL_ISOLATE)
            })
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
            .filter(|character| {
                !matches!(*character, LEFT_TO_RIGHT_ISOLATE | POP_DIRECTIONAL_ISOLATE)
            })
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
}
