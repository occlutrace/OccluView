//! Layer labels and hover paths resolved from file names, mesh names or a localized fallback.

use std::path::PathBuf;

use occluview_core::SceneMesh;

use crate::desktop::recent_files::path_display_name;
use crate::i18n::{LocaleManager, message_id};

/// Full path shown on row hover; falls back to `layer_label` when the path is empty.
pub(super) fn layer_hover_text(
    paths: &[PathBuf],
    entry: &SceneMesh,
    index: usize,
    locale: &LocaleManager,
) -> String {
    if let Some(path) = paths.get(index).filter(|path| !path.as_os_str().is_empty()) {
        return path.display().to_string();
    }
    layer_label(paths, entry, index, locale)
}

/// The file name when a non-empty path exists, then the mesh name when non-empty,
/// then the localized `layer-unnamed` message.
pub fn layer_label(
    paths: &[PathBuf],
    entry: &SceneMesh,
    index: usize,
    locale: &LocaleManager,
) -> String {
    if let Some(path) = paths.get(index).filter(|path| !path.as_os_str().is_empty()) {
        return path_display_name(path).unwrap_or_else(|| path.display().to_string());
    }
    if let Some(name) = entry.mesh.name().filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    locale.tr_with(
        message_id!("layer-unnamed"),
        &[("n", &(index + 1).to_string())],
    )
}

#[cfg(test)]
mod tests;
