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

/// File names the failure window lists before it counts the rest.
const LISTED_FILE_NAMES: usize = 3;

/// Localized GiB summary for a file above the import limit.
fn too_large_summary(locale: &crate::i18n::LocaleManager, error: &Error) -> Option<String> {
    let occluview_formats::FormatError::TooLarge { bytes, limit } =
        error.downcast_ref::<occluview_formats::FormatError>()?
    else {
        return None;
    };
    // Round up so a value above the limit cannot display as the limit.
    let size_gib = (gibibytes(*bytes) * GIBIBYTE_ROUNDING_SCALE).ceil() / GIBIBYTE_ROUNDING_SCALE;
    Some(locale.tr_with(
        crate::i18n::message_id!("load-file-too-large"),
        &[
            ("size", &locale.number_format().decimal(size_gib, 1)),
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
    // The window names the file and one short reason; the reader's own words wait
    // under the details. A size refusal keeps its sentence, because it says what
    // to do next.
    let summary = memory_budget_summary(locale, error)
        .or_else(|| too_large_summary(locale, error))
        .or_else(|| {
            file_names(paths)
                .map(|names| format!("{names}\n{}", locale.tr(short_reason_key(error))))
        })
        .unwrap_or_else(|| load_failure_summary(locale, action, error));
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

/// The kind of failure, in words a person opening a file can act on.
fn short_reason_key(error: &Error) -> crate::i18n::MessageId {
    use occluview_formats::FormatError;

    let io_kind = match error.downcast_ref::<FormatError>() {
        Some(FormatError::Truncated { .. }) => {
            return crate::i18n::message_id!("load-reason-incomplete");
        }
        Some(
            FormatError::BadSignature { .. } | FormatError::Malformed { .. } | FormatError::Core(_),
        ) => return crate::i18n::message_id!("load-reason-damaged"),
        Some(FormatError::Unsupported | FormatError::Deferred { .. }) => {
            return crate::i18n::message_id!("load-reason-unsupported");
        }
        Some(FormatError::UnsafePath { .. }) => {
            return crate::i18n::message_id!("load-reason-unsafe");
        }
        Some(FormatError::Io(io)) => Some(io.kind()),
        _ => error
            .downcast_ref::<std::io::Error>()
            .map(std::io::Error::kind),
    };
    match io_kind {
        Some(std::io::ErrorKind::NotFound) => crate::i18n::message_id!("load-reason-missing"),
        Some(std::io::ErrorKind::PermissionDenied) => {
            crate::i18n::message_id!("load-reason-denied")
        }
        Some(std::io::ErrorKind::UnexpectedEof) => {
            crate::i18n::message_id!("load-reason-incomplete")
        }
        _ => crate::i18n::message_id!("load-reason-unreadable"),
    }
}

/// The first few file names, one per line, with a count of the rest.
fn file_names(paths: &[PathBuf]) -> Option<String> {
    let mut names: Vec<String> = paths
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    if names.len() > LISTED_FILE_NAMES {
        let rest = names.len() - LISTED_FILE_NAMES;
        names.truncate(LISTED_FILE_NAMES);
        names.push(format!("+{rest}"));
    }
    (!names.is_empty()).then(|| names.join("\n"))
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
    let size = locale.number_format().decimal(size_gib, 1);
    let available = locale.number_format().decimal(gibibytes(*limit), 1);
    Some(match occluview_formats::memory_size_for(*estimated_bytes) {
        Some(memory) => locale.tr_with(
            crate::i18n::message_id!("load-memory-needs-larger-computer"),
            &[
                ("size", &size),
                ("limit", &available),
                ("memory", &memory.to_string()),
            ],
        ),
        None => locale.tr_with(
            crate::i18n::message_id!("load-memory-budget-exceeded"),
            &[("size", &size), ("limit", &available)],
        ),
    })
}

#[cfg(test)]
mod tests;
