use super::mesh_write_extension;
use occluview_formats::write::MeshWriteFormat;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// One destination per visible layer, initially guaranteed distinct.
///
/// Names come from each layer's source file stem or mesh name, so two layers
/// from different folders can propose the same path. A shared destination would
/// make the second write collide, so a colliding name gains a ` (2)` suffix.
/// Directory names count as taken, so nothing prompts; case variants collide
/// on macOS and Windows.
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

/// The lowercased file names already in `directory`. An unreadable directory
/// yields an empty set and lets the export fail on its own.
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
