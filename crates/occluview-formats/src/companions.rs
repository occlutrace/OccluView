//! Companion images for a mesh file: the image an OBJ reaches through `mtllib`/`map_Kd`, or
//! the one a PLY names in a `TextureFile` comment. When no such image is named, an OBJ with no
//! active face material or a PLY without `TextureFile` falls back to one unique PNG or JPEG
//! whose stem is the mesh stem, optionally followed by `_texture`, inside the mesh folder. A
//! missing or undecodable image leaves the mesh usable.

use std::path::{Path, PathBuf};

use occluview_core::{Mesh, MeshTexture};

use crate::error::FormatError;
use crate::read::read_file_bytes_with_limit;
use crate::texture_decode::decode_embedded_raster;

/// Largest material library read, in bytes; larger files are skipped.
const MAX_MATERIAL_LIBRARY_BYTES: u64 = 1 << 20;

/// Material libraries tried per OBJ; later `mtllib` lines are ignored.
const MAX_MATERIAL_LIBRARIES: usize = 64;

/// Largest companion image read, in bytes; larger files are skipped.
pub(crate) const MAX_COMPANION_IMAGE_BYTES: u64 = 64 << 20;

const SAME_STEM_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// Find and decode the texture this mesh names beside itself; an absent, unreadable,
/// oversized, or undecodable image yields `Ok(None)`.
///
/// # Errors
/// [`FormatError::Deferred`] for an OBJ material property this reader cannot preserve.
pub(crate) fn find(
    path: &Path,
    kind: LocateKind,
    bytes: &[u8],
) -> Result<Option<MeshTexture>, FormatError> {
    let Some(image) = locate(path, kind, bytes)? else {
        return Ok(None);
    };
    let Ok(image_bytes) = read_file_bytes_with_limit(&image, MAX_COMPANION_IMAGE_BYTES) else {
        return Ok(None);
    };
    Ok(decode_embedded_raster(image_bytes.as_slice(), "texture beside the mesh").ok())
}

/// Attach `atlas` unless the mesh already has a texture or has no UVs.
pub(crate) fn attach(mesh: &mut Mesh, atlas: Option<MeshTexture>) {
    if mesh.texture().is_some() || !mesh.has_uvs() {
        return;
    }
    if let Some(texture) = atlas {
        mesh.set_texture(texture);
    }
}

/// The named image; otherwise the same-stem image when no face material (OBJ) or `TextureFile` is set.
fn locate(path: &Path, kind: LocateKind, bytes: &[u8]) -> Result<Option<PathBuf>, FormatError> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    // A command-line relative path has an empty parent; its files are in the working directory.
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    Ok(match kind {
        LocateKind::Obj => material_image(directory, bytes)?.or_else(|| {
            used_face_material(bytes)
                .is_none()
                .then(|| same_stem_image(path, directory))
                .flatten()
        }),
        LocateKind::Ply => {
            let Ok(header) = crate::ply::header::parse(bytes) else {
                return Ok(None);
            };
            match header.texture.file.as_deref() {
                Some(name) => confined_path(directory, directory, name),
                None => same_stem_image(path, directory),
            }
        }
        LocateKind::NoLookup => None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocateKind {
    Obj,
    Ply,
    NoLookup,
}

impl LocateKind {
    pub(crate) fn for_kind(kind: crate::probe::FormatKind) -> Self {
        match kind {
            crate::probe::FormatKind::Obj => Self::Obj,
            crate::probe::FormatKind::Ply => Self::Ply,
            _ => Self::NoLookup,
        }
    }
}

/// Image of the material active at the first face (or the last `usemtl` when the file has no
/// face); when that material is unnamed, the first material section with an image.
fn material_image(directory: &Path, obj: &[u8]) -> Result<Option<PathBuf>, FormatError> {
    let used = used_face_material(obj);
    for library in directive_values(obj, "mtllib").take(MAX_MATERIAL_LIBRARIES) {
        let Some(library) = confined_path(directory, directory, &library) else {
            continue;
        };
        let Ok(text) = read_file_bytes_with_limit(&library, MAX_MATERIAL_LIBRARY_BYTES) else {
            continue;
        };
        let Ok(material_text) = std::str::from_utf8(text.as_slice()) else {
            continue;
        };
        let mut sections = vec![(None, Vec::new())];
        for line in material_text.trim_start_matches('\u{feff}').lines() {
            if let Some(name) = directives(line.as_bytes(), "newmtl").first() {
                sections.push((Some(name.clone()), Vec::new()));
            } else if let Some((_, lines)) = sections.last_mut() {
                lines.push(line);
            }
        }
        for (name, lines) in sections {
            if used
                .as_ref()
                .is_some_and(|used| name.as_ref() != Some(used))
            {
                continue;
            }
            let image = lines
                .iter()
                .flat_map(|line| directives(line.as_bytes(), "map_Kd"))
                .find_map(|image| confined_path(directory, library.parent()?, &image));
            if used.is_some() || image.is_some() {
                validate_material_properties(&lines)?;
            }
            if image.is_some() {
                return Ok(image);
            }
        }
    }
    Ok(None)
}

fn unsupported_material(property: &str) -> FormatError {
    FormatError::Deferred {
        format: "OBJ material",
        reason: format!("unsupported material property {property}; appearance cannot be preserved"),
    }
}

/// Validate the values this reader interprets; unrepresentable ones return `Deferred`.
fn validate_material_properties(lines: &[&str]) -> Result<(), FormatError> {
    for line in lines {
        let tokens: Vec<_> = without_inline_comment(line)
            .split_ascii_whitespace()
            .collect();
        match tokens.first().copied() {
            Some("Kd")
                if tokens.len() != 4
                    || tokens[1..]
                        .iter()
                        .any(|value| value.parse::<f64>().ok() != Some(1.0)) =>
            {
                return Err(unsupported_material("Kd"));
            }
            Some("map_Kd") => validate_map_properties(&tokens[1..])?,
            Some("d") if tokens.len() != 2 || tokens[1].parse::<f64>().ok() != Some(1.0) => {
                return Err(unsupported_material("d"));
            }
            Some("Tr") if tokens.len() != 2 || tokens[1].parse::<f64>().ok() != Some(0.0) => {
                return Err(unsupported_material("Tr"));
            }
            Some("map_d") => return Err(unsupported_material("map_d")),
            _ => {}
        }
    }
    Ok(())
}

fn validate_map_properties(mut tokens: &[&str]) -> Result<(), FormatError> {
    while let Some(option) = tokens
        .first()
        .copied()
        .filter(|value| value.starts_with('-'))
    {
        tokens = &tokens[1..];
        if option == "-mm" {
            if tokens.len() < 2
                || tokens[0].parse::<f64>().ok() != Some(0.0)
                || tokens[1].parse::<f64>().ok() != Some(1.0)
            {
                return Err(unsupported_material(option));
            }
            tokens = &tokens[2..];
            continue;
        }
        let expected = match option {
            "-s" => 1.0,
            "-o" | "-t" => 0.0,
            _ => return Err(unsupported_material(option)),
        };
        let mut count = 0;
        while count < 3 {
            let Some(value) = tokens.first().and_then(|value| value.parse::<f64>().ok()) else {
                break;
            };
            if value.partial_cmp(&expected) != Some(std::cmp::Ordering::Equal) {
                return Err(unsupported_material(option));
            }
            tokens = &tokens[1..];
            count += 1;
        }
        if count == 0 {
            return Err(unsupported_material(option));
        }
    }
    Ok(())
}

/// Material active at the first face, or the last `usemtl` when the file has no face.
fn used_face_material(obj: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(obj).ok()?;
    let mut current = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        match line.split_ascii_whitespace().next() {
            Some("usemtl") => {
                current = directives(line.as_bytes(), "usemtl").into_iter().next();
            }
            Some("f") => return current,
            _ => {}
        }
    }
    current
}

/// `keyword` values in file order, options stripped, inner whitespace collapsed.
fn directive_values<'a>(bytes: &'a [u8], keyword: &'a str) -> impl Iterator<Item = String> + 'a {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    std::str::from_utf8(bytes)
        .into_iter()
        .flat_map(str::lines)
        .filter_map(move |line| {
            let line = line.trim();
            let rest = line.strip_prefix(keyword)?;
            // `mtllib` must not match `mtllibfoo`.
            if !rest.starts_with(char::is_whitespace) {
                return None;
            }
            let rest = without_inline_comment(rest).trim();
            let tokens: Vec<&str> = rest.split_ascii_whitespace().collect();
            let value_start = strip_options(&tokens);
            let value = tokens[value_start..]
                .join(" ")
                .trim_matches('"')
                .trim()
                .to_string();
            (!value.is_empty()).then_some(value)
        })
}

fn directives(bytes: &[u8], keyword: &str) -> Vec<String> {
    directive_values(bytes, keyword).collect()
}

/// Index of the first token after any leading MTL options.
fn strip_options(tokens: &[&str]) -> usize {
    let mut index = 0;
    while let Some(option) = tokens.get(index).copied() {
        if !option.starts_with('-') {
            break;
        }
        index += 1;
        if matches!(option, "-s" | "-o" | "-t") {
            for _ in 0..3 {
                if tokens
                    .get(index)
                    .is_none_or(|value| value.parse::<f64>().is_err())
                {
                    break;
                }
                index += 1;
            }
            continue;
        }
        let arguments = match option {
            "-mm" => 2,
            "-bm" | "-cc" | "-clamp" | "-blendu" | "-blendv" | "-texres" | "-imfchan" | "-type"
            | "-boost" => 1,
            _ => 0,
        };
        if index.saturating_add(arguments) > tokens.len() {
            return tokens.len();
        }
        index += arguments;
    }
    index
}

/// Resolve `name` under `directory`, refusing anything outside `root` by `..` or symlink.
fn confined_path(root: &Path, directory: &Path, name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    let root = root.canonicalize().ok()?;
    let directory = directory.canonicalize().ok()?;
    if !directory.starts_with(&root) {
        return None;
    }
    let candidate = directory.join(&name);
    if let Ok(resolved) = candidate.canonicalize() {
        return resolved.starts_with(&root).then_some(resolved);
    }
    // A Windows export may change only the spelling; resolve against this mesh folder.
    let mut relative = directory.strip_prefix(&root).ok()?.to_path_buf();
    for component in Path::new(&name).components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !relative.pop() {
                    return None;
                }
            }
            std::path::Component::Normal(part) => relative.push(part),
            _ => return None,
        }
    }
    let mut resolved = root.clone();
    for component in relative.components() {
        let part = component.as_os_str();
        let exact = resolved.join(part);
        if exact.exists() {
            resolved = exact;
            continue;
        }
        let name = part.to_str()?;
        let mut matches = std::fs::read_dir(&resolved)
            .ok()?
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|value| value.to_lowercase() == name.to_lowercase())
            });
        let found = matches.next()?.path();
        if matches.next().is_some() {
            return None;
        }
        resolved = found;
    }
    let resolved = resolved.canonicalize().ok()?;
    resolved.starts_with(&root).then_some(resolved)
}

fn same_stem_image(path: &Path, directory: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().to_lowercase();
    let entries = std::fs::read_dir(directory).ok()?;
    // Case-insensitive; only the listed extensions count.
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|candidate| {
            let Some(name) = candidate.file_name().and_then(|name| name.to_str()) else {
                return false;
            };
            let lower = name.to_lowercase();
            let Some((candidate_stem, candidate_extension)) = lower.rsplit_once('.') else {
                return false;
            };
            (candidate_stem == stem || candidate_stem == format!("{stem}_texture"))
                && SAME_STEM_EXTENSIONS.contains(&candidate_extension)
                && candidate.is_file()
        })
        .collect();
    if found.len() != 1 {
        return None;
    }
    let candidate = found.pop()?;
    confined_path(directory, directory, candidate.file_name()?.to_str()?)
}

/// Cut an unquoted `#` at the start of a token; a `#` inside a filename is kept.
fn without_inline_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut previous_space = true;
    for (index, ch) in line.char_indices() {
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '#' && !quoted && previous_space {
            return &line[..index];
        }
        previous_space = ch.is_whitespace();
    }
    line
}

#[cfg(test)]
mod tests;
