//! Companion images for a mesh file: the one an OBJ names through `mtllib`/`map_Kd` or a PLY
//! names in a `TextureFile` comment, with a same-stem PNG or JPEG fallback.

use std::path::{Path, PathBuf};

use occluview_core::{Mesh, MeshTexture};

use crate::error::FormatError;
use crate::read::read_file_bytes_any_extension;
use crate::support::texture_decode::decode_embedded_raster;

const MAX_MATERIAL_LIBRARY_BYTES: u64 = 1 << 20;

pub(crate) const MAX_MATERIAL_LIBRARIES: usize = 64;

/// Largest companion image read, in bytes; larger files are skipped.
pub(crate) const MAX_COMPANION_IMAGE_BYTES: u64 = 64 << 20;

const SAME_STEM_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

pub(crate) fn load(image: &Path) -> Option<MeshTexture> {
    let image_bytes = read_file_bytes_any_extension(image, MAX_COMPANION_IMAGE_BYTES).ok()?;
    decode_embedded_raster(&image_bytes, "texture beside the mesh").ok()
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

/// What the files beside a mesh add to it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Companion {
    /// Existing image the mesh names, or the one that shares its stem.
    pub(crate) image: Option<PathBuf>,
    /// The face material has a `Kd` other than white. It is not mixed into the scan colors.
    pub(crate) material_color_ignored: bool,
}

/// The image and material this mesh names beside itself.
///
/// # Errors
/// [`FormatError::Deferred`] for material opacity or a texture transform, which this reader
/// cannot preserve.
pub(crate) fn locate(
    path: &Path,
    kind: LocateKind,
    bytes: &[u8],
) -> Result<Companion, FormatError> {
    let bytes = crate::strip_utf8_bom(bytes);
    // A command-line relative path has an empty parent; its files are in the working directory.
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    match kind {
        LocateKind::Obj => {
            let mut companion = obj_material(directory, bytes)?;
            if companion.image.is_none() && used_face_material(bytes).is_none() {
                companion.image = same_stem_image(path, directory);
            }
            Ok(companion)
        }
        LocateKind::Ply => {
            let Ok(header) = crate::ply::header::parse(bytes) else {
                return Ok(Companion::default());
            };
            let image = match header.texture.file.as_deref() {
                Some(name) => confined_path(directory, directory, name),
                None => same_stem_image(path, directory),
            };
            Ok(Companion {
                image,
                material_color_ignored: false,
            })
        }
        LocateKind::NoLookup => Ok(Companion::default()),
    }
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

fn obj_material(directory: &Path, obj: &[u8]) -> Result<Companion, FormatError> {
    let used = used_face_material(obj);
    let mut companion = Companion::default();
    for library in material_libraries(obj).take(MAX_MATERIAL_LIBRARIES) {
        let Some(library) = confined_path(directory, directory, &library) else {
            continue;
        };
        let Ok(text) = read_file_bytes_any_extension(&library, MAX_MATERIAL_LIBRARY_BYTES) else {
            continue;
        };
        let Ok(material_text) = std::str::from_utf8(&text) else {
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
                companion.material_color_ignored |= has_diffuse_color(&lines);
            }
            if image.is_some() {
                companion.image = image;
                return Ok(companion);
            }
        }
    }
    Ok(companion)
}

/// Whether a `Kd` line holds anything but white; `Kd 1` stands for three equal channels.
fn has_diffuse_color(lines: &[&str]) -> bool {
    lines.iter().any(|line| {
        let mut tokens = without_inline_comment(line).split_ascii_whitespace();
        if tokens.next() != Some("Kd") {
            return false;
        }
        let channels: Vec<_> = tokens.map(|value| value.parse::<f64>().ok()).collect();
        !(1..=3).contains(&channels.len()) || channels.iter().any(|value| *value != Some(1.0))
    })
}

fn unsupported_material() -> FormatError {
    FormatError::Deferred {
        format: "OBJ material",
        reason: "unsupported material property; appearance cannot be preserved".to_string(),
    }
}

pub(crate) fn validate_material_properties(lines: &[&str]) -> Result<(), FormatError> {
    for line in lines {
        let tokens: Vec<_> = without_inline_comment(line)
            .split_ascii_whitespace()
            .collect();
        match tokens.first().copied() {
            Some("map_Kd") => validate_map_properties(&tokens[1..])?,
            Some("d") if tokens.len() != 2 || tokens[1].parse::<f64>().ok() != Some(1.0) => {
                return Err(unsupported_material());
            }
            Some("Tr") if tokens.len() != 2 || tokens[1].parse::<f64>().ok() != Some(0.0) => {
                return Err(unsupported_material());
            }
            Some("map_d") => return Err(unsupported_material()),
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
                return Err(unsupported_material());
            }
            tokens = &tokens[2..];
            continue;
        }
        let expected = match option {
            "-s" => 1.0,
            "-o" | "-t" => 0.0,
            _ => return Err(unsupported_material()),
        };
        let mut count = 0;
        while count < 3 {
            let Some(value) = tokens.first().and_then(|value| value.parse::<f64>().ok()) else {
                break;
            };
            if value.partial_cmp(&expected) != Some(std::cmp::Ordering::Equal) {
                return Err(unsupported_material());
            }
            tokens = &tokens[1..];
            count += 1;
        }
        if count == 0 {
            return Err(unsupported_material());
        }
    }
    Ok(())
}

pub(crate) fn used_face_material(obj: &[u8]) -> Option<String> {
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
    None
}

/// Text after `keyword` on each line that starts with it, inline comment removed.
fn directive_rests<'a>(bytes: &'a [u8], keyword: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let bytes = crate::strip_utf8_bom(bytes);
    std::str::from_utf8(bytes)
        .into_iter()
        .flat_map(str::lines)
        .filter_map(move |line| {
            let line = line.trim();
            let rest = line.strip_prefix(keyword)?;
            // A keyword must not match a longer word.
            if !rest.starts_with(char::is_whitespace) {
                return None;
            }
            Some(without_inline_comment(rest).trim())
        })
}

/// Library paths a `mtllib` line may name: the whole value first, since exporters write names
/// with spaces unquoted, then each quoted or unquoted filename of a line that lists several.
fn material_libraries(object: &[u8]) -> impl Iterator<Item = String> + '_ {
    directive_rests(object, "mtllib").flat_map(|rest| {
        let tokens: Vec<&str> = rest.split_ascii_whitespace().collect();
        let value_start = strip_options(&tokens);
        let value = tokens[value_start..].join(" ");
        let names = split_quoted_names(&value);
        let whole = (names.len() > 1 && !value.contains('"')).then_some(value);
        whole.into_iter().chain(names)
    })
}

fn split_quoted_names(value: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut name = String::new();
    let mut quoted = false;
    for ch in value.chars() {
        match ch {
            '"' => quoted = !quoted,
            ch if ch.is_ascii_whitespace() && !quoted => {
                if !name.is_empty() {
                    names.push(std::mem::take(&mut name));
                }
            }
            ch => name.push(ch),
        }
    }
    if !name.is_empty() {
        names.push(name);
    }
    names
}

pub(crate) fn directive_values<'a>(
    bytes: &'a [u8],
    keyword: &'a str,
) -> impl Iterator<Item = String> + 'a {
    directive_rests(bytes, keyword).filter_map(|rest| {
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

pub(crate) fn directives(bytes: &[u8], keyword: &str) -> Vec<String> {
    directive_values(bytes, keyword).collect()
}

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
