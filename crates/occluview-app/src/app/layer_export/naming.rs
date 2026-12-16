//! Layer export naming: unique destinations, default stems, and filename sanitization.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use occluview_core::Scene;
use occluview_formats::write::{MeshWriteFormat, normalize_output_path};

use super::mesh_write_extension;
use super::source_path_for_export_defaults;

/// One destination per layer, unique within `directory` ignoring case and existing files;
/// a clash gets " (2)", " (3)", ... before the extension.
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

/// Locale-independent stem for default export filenames.
fn ascii_layer_stem(index: usize) -> String {
    format!("layer-{}", index.saturating_add(1))
}

pub(in crate::app) fn default_layer_export_stem(
    paths: &[PathBuf],
    scene: &Scene,
    index: usize,
    format: MeshWriteFormat,
) -> String {
    let source_stem = source_path_for_export_defaults(paths, index)
        .and_then(|path| path.file_stem())
        .and_then(|stem| stem.to_str());
    let raw = source_stem.or_else(|| {
        scene
            .meshes()
            .get(index)
            .and_then(|entry| entry.mesh.name())
    });
    let stem = raw
        .map(sanitize_filename_stem)
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| ascii_layer_stem(index));
    strip_repeated_export_suffix(stem, format)
}

fn strip_repeated_export_suffix(mut stem: String, format: MeshWriteFormat) -> String {
    let extension = mesh_write_extension(format);
    while let Some((prefix, suffix)) = stem.rsplit_once('.') {
        if !suffix.eq_ignore_ascii_case(extension) {
            break;
        }
        stem = prefix.to_owned();
    }
    stem
}

pub(in crate::app) fn normalize_layer_export_path(
    path: PathBuf,
    fallback_format: MeshWriteFormat,
) -> PathBuf {
    let path = if path.extension().is_none() {
        path.with_extension(mesh_write_extension(fallback_format))
    } else {
        path
    };
    normalize_output_path(path)
}

pub(super) fn default_layer_export_name(
    paths: &[PathBuf],
    scene: &Scene,
    index: usize,
    format: MeshWriteFormat,
) -> String {
    let stem = default_layer_export_stem(paths, scene, index, format);

    format!("{stem}-edited.{}", mesh_write_extension(format))
}

pub(super) fn sanitize_filename_stem(raw: &str) -> String {
    let cleaned = raw
        .trim()
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            character if character.is_control() => '_',
            character => character,
        })
        .collect::<String>()
        .trim_matches(['.', ' '])
        .to_string();
    if is_windows_device_stem(&cleaned) {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

fn is_windows_device_stem(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or_default();
    matches!(
        base.to_ascii_lowercase().as_str(),
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    )
}
