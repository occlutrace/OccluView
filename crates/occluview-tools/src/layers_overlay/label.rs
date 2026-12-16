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
mod tests {
    use occluview_core::Mesh;

    use super::*;

    fn english() -> LocaleManager {
        LocaleManager::for_tests()
    }

    #[test]
    fn layer_label_prefers_file_name() {
        let entry = SceneMesh::new(Mesh::empty());
        let paths = vec![PathBuf::from(r"C:\cases\lower_scan.glb")];

        assert_eq!(layer_label(&paths, &entry, 0, &english()), "lower_scan.glb");
    }

    #[test]
    fn layer_label_falls_back_to_mesh_name_then_index() {
        let named = SceneMesh::new(
            Mesh::new(Some("Upper arch".into()), vec![], vec![]).expect("named mesh"),
        );
        let unnamed = SceneMesh::new(Mesh::empty());

        assert_eq!(layer_label(&[], &named, 0, &english()), "Upper arch");
        assert_eq!(
            layer_label(&[], &unnamed, 1, &english()),
            // Interpolated numbers carry Fluent bidi isolation marks.
            "layer \u{2068}2\u{2069}"
        );
    }

    #[test]
    fn empty_placeholder_path_falls_back_to_mesh_name_and_non_empty_hover() {
        let named =
            SceneMesh::new(Mesh::new(Some("Part B".into()), vec![], vec![]).expect("named mesh"));
        let placeholder = vec![PathBuf::new()];

        assert_eq!(layer_label(&placeholder, &named, 0, &english()), "Part B");
        assert_eq!(
            layer_hover_text(&placeholder, &named, 0, &english()),
            "Part B"
        );
    }

    #[test]
    fn layer_hover_text_prefers_full_path_for_a_non_empty_path() {
        let entry = SceneMesh::new(Mesh::empty());
        let paths = vec![PathBuf::from(r"C:\cases\lower_scan.glb")];
        assert_eq!(
            layer_hover_text(&paths, &entry, 0, &english()),
            r"C:\cases\lower_scan.glb"
        );
    }
}
