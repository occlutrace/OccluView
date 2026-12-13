//! Versioned atomic sidecar for the manual UI language preference. It lives
//! outside `settings.json`, which an older binary would rewrite without the
//! field, and corruption degrades to `Auto` without touching `Settings`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::Path;

use super::tags;

/// Sidecar file name, stored in the state directory.
pub(crate) const SIDECAR_FILE: &str = "ui-language-preference.json";
/// Schema version of the sidecar document.
pub(crate) const SIDECAR_SCHEMA_VERSION: u32 = 1;

/// UI language preference: system-driven or an explicit canonical tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UiLanguagePreference {
    /// Resolve from the OS preferred-language list.
    Auto,
    /// Manual choice, canonical BCP-47; always beats `Auto`.
    Explicit(&'static str),
}

impl UiLanguagePreference {
    /// Catalog tag for this preference; `Explicit` wins.
    pub(crate) fn effective_tag(&self, auto_resolved: &'static str) -> &'static str {
        match self {
            Self::Auto => auto_resolved,
            Self::Explicit(tag) => tag,
        }
    }
}

/// Locale-invariant diagnostic code for sidecar problems.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidecarDiagnostic {
    /// File exists but is not valid JSON or has the wrong schema.
    Malformed,
    /// File parses but the stored preference value is not usable.
    InvalidValue,
    /// File could not be read (permissions, directory missing, ...).
    Unreadable,
    /// Schema version other than the current one; the file is left in place.
    UnsupportedVersion,
}

#[derive(Debug, Serialize, Deserialize)]
struct SidecarDocument {
    version: u32,
    preference: String,
}

/// Load the preference; any problem falls back to `Auto` with a diagnostic.
pub(crate) fn load(state_dir: &Path) -> (UiLanguagePreference, Option<SidecarDiagnostic>) {
    let path = state_dir.join(SIDECAR_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (UiLanguagePreference::Auto, None);
        }
        Err(_) => {
            return (
                UiLanguagePreference::Auto,
                Some(SidecarDiagnostic::Unreadable),
            )
        }
    };
    let Ok(document) = serde_json::from_slice::<SidecarDocument>(&bytes) else {
        quarantine_corrupt(&path);
        return (
            UiLanguagePreference::Auto,
            Some(SidecarDiagnostic::Malformed),
        );
    };
    if document.version != SIDECAR_SCHEMA_VERSION {
        return (
            UiLanguagePreference::Auto,
            Some(SidecarDiagnostic::UnsupportedVersion),
        );
    }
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

/// Persist the preference atomically; refuses an invalid explicit tag.
pub(crate) fn save(state_dir: &Path, preference: &UiLanguagePreference) -> Result<()> {
    let value: &str = match preference {
        UiLanguagePreference::Auto => "auto",
        UiLanguagePreference::Explicit(tag) => {
            if tags::validate_explicit(tag).is_none() {
                anyhow::bail!("refusing to persist invalid language tag");
            }
            tag
        }
    };
    let document = SidecarDocument {
        version: SIDECAR_SCHEMA_VERSION,
        preference: value.to_owned(),
    };
    let path = state_dir.join(SIDECAR_FILE);
    let parent = path
        .parent()
        .context("language preference path has no parent directory")?;
    std::fs::create_dir_all(parent).context("could not create application state directory")?;

    let bytes =
        serde_json::to_vec_pretty(&document).context("could not serialize language preference")?;
    let temporary = path.with_extension("json.tmp");
    if let Err(error) = write_temporary(&temporary, &bytes) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&temporary, &path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error).context("could not replace language preference file");
    }
    Ok(())
}

/// Keep the corrupt file for diagnosis; failures here are non-fatal.
fn quarantine_corrupt(path: &Path) {
    let backup = path.with_extension("json.bak");
    // `rename` fails on Windows when the target exists; drop the stale backup.
    let _ = std::fs::remove_file(&backup);
    let _ = std::fs::rename(path, &backup);
}

fn write_temporary(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file =
        std::fs::File::create(path).context("could not create language preference file")?;
    file.write_all(bytes)
        .context("could not write language preference file")?;
    file.sync_all()
        .context("could not flush language preference file")?;
    Ok(())
}


#[cfg(test)]
mod tests;
