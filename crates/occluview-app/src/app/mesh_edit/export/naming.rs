use super::mesh_write_extension;
use occluview_formats::write::MeshWriteFormat;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// One distinct destination per layer. Collisions gain a ` (2)` suffix; names
/// compare case-insensitively.
pub(in crate::app) fn unique_layer_export_paths(
    directory: &Path,
    layers: &[(String, MeshWriteFormat)],
) -> Vec<PathBuf> {
    let mut taken: HashSet<String> = existing_file_names(directory);
    let mut destinations = Vec::with_capacity(layers.len());
    for (stem, format) in layers {
        let extension = mesh_write_extension(*format);
        let mut candidate = format!("{stem}.{extension}");
        let mut ordinal = 2usize;
        while !taken.insert(candidate.to_lowercase()) {
            candidate = format!("{stem} ({ordinal}).{extension}");
            ordinal += 1;
        }
        destinations.push(directory.join(candidate));
    }
    destinations
}

/// Lowercased names already in `directory`; empty when it cannot be read.
fn existing_file_names(directory: &Path) -> HashSet<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return HashSet::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| name.to_lowercase())
        .collect()
}
