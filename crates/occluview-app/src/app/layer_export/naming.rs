use super::mesh_write_extension;
use super::source_path_for_export_defaults;
use occluview_core::Scene;
use occluview_formats::write::MeshWriteFormat;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Destinations for a batch export, one per layer, unique within `directory`
/// regardless of case and among names already on disk when the directory can be read. A clash gets
/// " (2)", " (3)", ... before the extension. `stem` is a bare file name.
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

/// Export name stem: the source file's stem, else the mesh name, else a numbered fallback.
pub(in crate::app) fn default_layer_export_stem(
    paths: &[PathBuf],
    scene: &Scene,
    index: usize,
    format: MeshWriteFormat,
) -> String {
    // Source stem, then mesh name, then a numbered fallback.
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
        .unwrap_or_else(|| crate::layers_overlay::ascii_layer_stem(index));
    strip_repeated_export_suffix(stem, format)
}

/// Drop a source extension that would be emitted twice (`upper.stl` -> `upper`).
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

/// Add the default extension when missing, then collapse an extension the dialog appended twice.
pub(in crate::app) fn normalize_layer_export_path(
    path: PathBuf,
    fallback_format: MeshWriteFormat,
) -> PathBuf {
    let path = if path.extension().is_none() {
        path.with_extension(mesh_write_extension(fallback_format))
    } else {
        path
    };
    collapse_repeated_terminal_extension(path)
}

/// Collapse a terminal extension that a native dialog appended twice
/// (`scan.stl.stl` -> `scan.stl`); `scan.stl.obj` still selects OBJ.
fn collapse_repeated_terminal_extension(path: PathBuf) -> PathBuf {
    let Some(extension) = path.extension().map(OsStr::to_os_string) else {
        return path;
    };
    if extension.is_empty() {
        return path;
    }
    let Some(mut base) = path.file_stem().map(OsStr::to_os_string) else {
        return path;
    };

    let mut repeated = false;
    while let Some(nested_extension) = Path::new(base.as_os_str()).extension() {
        if !os_str_ascii_case_equal(nested_extension, extension.as_os_str()) {
            break;
        }
        let Some(nested_stem) = Path::new(base.as_os_str()).file_stem() else {
            break;
        };
        base = nested_stem.to_os_string();
        repeated = true;
    }
    if !repeated {
        return path;
    }

    let mut file_name = base;
    file_name.push(".");
    file_name.push(extension);
    path.with_file_name(file_name)
}

fn os_str_ascii_case_equal(left: &OsStr, right: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        left.as_bytes().eq_ignore_ascii_case(right.as_bytes())
    }
    #[cfg(not(unix))]
    {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    }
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
