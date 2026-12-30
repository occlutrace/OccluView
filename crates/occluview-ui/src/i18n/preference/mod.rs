//! Versioned sidecar for the manual UI language preference, written to a
//! temporary file and renamed into place, and stored outside `settings.json` so
//! an older binary cannot drop it. Corruption degrades to `Auto`.

use std::io::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use occluview_i18n::tags;

const SIDECAR_FILE: &str = "ui-language-preference.json";

const SIDECAR_SCHEMA_VERSION: u32 = 1;

/// Saved language choice: follow the OS list or pin a known tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiLanguagePreference {
    /// Resolve from the OS preferred-language list.
    Auto,
    /// Manual choice from the resolver's known tags; takes precedence over `Auto`.
    Explicit(&'static str),
}

/// Failure while persisting the manual UI language preference.
#[derive(Debug, thiserror::Error)]
pub enum PreferenceSaveError {
    /// Refuses to write a tag that is not one of the known explicit choices.
    #[error("refusing to persist invalid language tag")]
    InvalidTag,
    /// The computed sidecar path has no parent directory.
    #[error("language preference path has no parent directory")]
    MissingParent,
    /// Creating the application state directory failed.
    #[error("could not create application state directory: {0}")]
    CreateStateDirectory(#[source] std::io::Error),
    /// Serializing the sidecar document failed.
    #[error("could not serialize language preference: {0}")]
    Serialize(#[source] serde_json::Error),
    /// Creating the temporary sidecar file failed.
    #[error("could not create language preference file: {0}")]
    CreateTemporary(#[source] std::io::Error),
    /// Writing the temporary sidecar file failed.
    #[error("could not write language preference file: {0}")]
    Write(#[source] std::io::Error),
    /// Flushing the temporary sidecar file failed.
    #[error("could not flush language preference file: {0}")]
    Flush(#[source] std::io::Error),
    /// Replacing the sidecar with the temporary file failed.
    #[error("could not replace language preference file: {0}")]
    Replace(#[source] std::io::Error),
}

impl UiLanguagePreference {
    /// Resolve `Auto` from the OS tag; keep an explicit tag.
    pub(super) fn effective_tag(&self, auto_resolved: &'static str) -> &'static str {
        match self {
            Self::Auto => auto_resolved,
            Self::Explicit(tag) => tag,
        }
    }
}

/// Reason a saved preference was not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarDiagnostic {
    /// The sidecar file could not be parsed as JSON and is quarantined.
    Malformed,
    /// Tag is unavailable or malformed; a malformed tag is quarantined.
    InvalidValue,
    /// The sidecar file could not be read from disk.
    Unreadable,
    /// Unknown schema version; the file is left in place.
    UnsupportedVersion,
}

#[derive(Debug, Serialize, Deserialize)]
struct SidecarDocument {
    version: u32,
    preference: String,
}

/// The part every schema version keeps, read before the rest of the document.
#[derive(Debug, Deserialize)]
struct SidecarVersion {
    version: u32,
}

/// Load the preference; any problem falls back to `Auto` with a diagnostic.
pub(super) fn load(state_dir: &Path) -> (UiLanguagePreference, Option<SidecarDiagnostic>) {
    let path = state_dir.join(SIDECAR_FILE);
    let bytes = match occluview_formats::read_regular_file(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (UiLanguagePreference::Auto, None);
        }
        Err(_) => {
            return (
                UiLanguagePreference::Auto,
                Some(SidecarDiagnostic::Unreadable),
            );
        }
    };
    // A newer schema may carry other fields; it must not be read as corruption.
    if serde_json::from_slice::<SidecarVersion>(&bytes)
        .is_ok_and(|header| header.version != SIDECAR_SCHEMA_VERSION)
    {
        return (
            UiLanguagePreference::Auto,
            Some(SidecarDiagnostic::UnsupportedVersion),
        );
    }
    let Ok(document) = serde_json::from_slice::<SidecarDocument>(&bytes) else {
        quarantine_corrupt(&path);
        return (
            UiLanguagePreference::Auto,
            Some(SidecarDiagnostic::Malformed),
        );
    };
    let value = document.preference.trim();
    if value.eq_ignore_ascii_case("auto") {
        (UiLanguagePreference::Auto, None)
    } else if let Some(tag) = tags::validate_explicit(value) {
        (UiLanguagePreference::Explicit(tag), None)
    } else if tags::canonicalize(value).is_some() {
        // Well-formed BCP-47 with no catalog: keep the file, run `Auto` now.
        (
            UiLanguagePreference::Auto,
            Some(SidecarDiagnostic::InvalidValue),
        )
    } else {
        quarantine_corrupt(&path);
        (
            UiLanguagePreference::Auto,
            Some(SidecarDiagnostic::InvalidValue),
        )
    }
}

/// Write the preference through a temporary file and rename; refuses an invalid explicit tag.
///
/// # Errors
/// Returns an error when the tag is not a valid explicit tag, when the state
/// directory cannot be created, when the preference cannot be serialized, or
/// when the temporary file cannot be written or renamed into place.
pub fn save(
    state_dir: &Path,
    preference: &UiLanguagePreference,
) -> Result<(), PreferenceSaveError> {
    let value: &str = match preference {
        UiLanguagePreference::Auto => "auto",
        UiLanguagePreference::Explicit(tag) => {
            if tags::validate_explicit(tag).is_none() {
                return Err(PreferenceSaveError::InvalidTag);
            }
            tag
        }
    };
    let document = SidecarDocument {
        version: SIDECAR_SCHEMA_VERSION,
        preference: value.to_owned(),
    };
    let path = state_dir.join(SIDECAR_FILE);
    let parent = path.parent().ok_or(PreferenceSaveError::MissingParent)?;
    std::fs::create_dir_all(parent).map_err(PreferenceSaveError::CreateStateDirectory)?;

    let bytes = serde_json::to_vec_pretty(&document).map_err(PreferenceSaveError::Serialize)?;
    let temporary = path.with_extension("json.tmp");
    if let Err(error) = write_temporary(&temporary, &bytes) {
        occluview_formats::remove_best_effort(&temporary);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&temporary, &path) {
        occluview_formats::remove_best_effort(&temporary);
        return Err(PreferenceSaveError::Replace(error));
    }
    Ok(())
}

/// Keep the corrupt file for diagnosis; failures here are non-fatal.
fn quarantine_corrupt(path: &Path) {
    let backup = path.with_extension("json.bak");
    occluview_formats::remove_best_effort(&backup);
    // Best-effort quarantine; the read error is already reported.
    drop(std::fs::rename(path, &backup));
}

fn write_temporary(path: &Path, bytes: &[u8]) -> Result<(), PreferenceSaveError> {
    let mut file = std::fs::File::create(path).map_err(PreferenceSaveError::CreateTemporary)?;
    file.write_all(bytes).map_err(PreferenceSaveError::Write)?;
    file.sync_all().map_err(PreferenceSaveError::Flush)?;
    Ok(())
}

#[cfg(test)]
mod tests;
