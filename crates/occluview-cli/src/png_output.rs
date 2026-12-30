//! Atomic PNG publication: write a temporary sibling, sync it, then link or replace it.

use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Result, anyhow};

pub(crate) fn normalize_path(path: PathBuf) -> Result<PathBuf> {
    let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
        return Err(anyhow!("thumbnail output must end in .png"));
    };
    if !extension.eq_ignore_ascii_case("png") {
        return Err(anyhow!(
            "thumbnail output must end in .png; got .{extension}"
        ));
    }
    Ok(path)
}

/// Write `image` as PNG at `path` via a synced temporary sibling, then link or replace.
pub(crate) fn write_atomically(
    path: &Path,
    image: &image::RgbaImage,
    overwrite: bool,
) -> Result<()> {
    let destination = if overwrite {
        occluview_formats::resolve_overwrite_destination(path)?
    } else {
        path.to_path_buf()
    };
    let path = destination.as_path();
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .unwrap_or_else(|| OsStr::new("thumbnail.png"));
    let (temporary, file) = reserve_temp(parent, file_name)?;
    let result = (|| -> Result<()> {
        #[cfg(unix)]
        if overwrite && let Ok(metadata) = std::fs::metadata(path) {
            file.set_permissions(metadata.permissions())?;
        }
        let mut writer = BufWriter::new(file);
        image.write_to(&mut writer, image::ImageFormat::Png)?;
        writer.flush()?;
        writer
            .into_inner()
            .map_err(std::io::IntoInnerError::into_error)?
            .sync_all()?;
        Ok(())
    })();
    if let Err(error) = result {
        occluview_formats::remove_best_effort(&temporary);
        return Err(error);
    }
    let published = if overwrite {
        replace_file::replace(&temporary, path)
    } else {
        std::fs::hard_link(&temporary, path)
    };
    if let Err(error) = published {
        occluview_formats::remove_best_effort(&temporary);
        return Err(error.into());
    }
    if !overwrite {
        occluview_formats::remove_best_effort(&temporary);
    }
    Ok(())
}

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn reserve_temp(parent: &Path, file_name: &OsStr) -> Result<(PathBuf, File)> {
    let file_name = file_name.to_string_lossy();
    let file_name: String = file_name.chars().take(48).collect();
    for _ in 0..16 {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = OsString::from(".");
        temporary_name.push(file_name.as_str());
        temporary_name.push(format!(".occluview-{id}.tmp.png"));
        let temporary = parent.join(temporary_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(anyhow!("could not reserve a temporary thumbnail path"))
}

#[cfg(not(windows))]
mod replace_file {
    use std::path::Path;

    pub(super) fn replace(temporary: &Path, destination: &Path) -> std::io::Result<()> {
        std::fs::rename(temporary, destination)
    }
}

#[cfg(windows)]
mod replace_file {
    #![allow(
        unsafe_code,
        reason = "MoveFileExW write-through replacement is the crate's only Windows FFI call"
    )]

    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    use windows::core::PCWSTR;

    pub(super) fn replace(temporary: &Path, destination: &Path) -> std::io::Result<()> {
        let temporary: Vec<u16> = temporary
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let destination: Vec<u16> = destination
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: both paths are NUL-terminated wide strings that outlive the call.
        unsafe {
            MoveFileExW(
                PCWSTR(temporary.as_ptr()),
                PCWSTR(destination.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|error| std::io::Error::other(error.to_string()))
    }
}

fn path_is_occupied(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Longest file name component the common filesystems take, in bytes.
const MAX_NAME_BYTES: usize = 255;

/// Room for the longest suffix, `-thumb-999.png`.
const MAX_SUFFIX_BYTES: usize = 14;

/// `stem` cut so that the thumbnail name stays one legal component.
fn fit_stem(stem: OsString) -> OsString {
    let limit = MAX_NAME_BYTES - MAX_SUFFIX_BYTES;
    if stem.len() <= limit {
        return stem;
    }
    let text = stem.to_string_lossy();
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    OsString::from(&text[..end])
}

pub(crate) fn implicit_path(file: &Path) -> Result<PathBuf> {
    let stem = file
        .file_stem()
        .map_or_else(|| OsString::from("thumbnail"), OsStr::to_os_string);
    let stem = fit_stem(stem);
    let mut candidate = file.to_path_buf();
    let mut name = stem.clone();
    name.push("-thumb.png");
    candidate.set_file_name(name);
    if !path_is_occupied(&candidate) {
        return Ok(candidate);
    }
    for index in 2..1000u32 {
        let mut name = stem.clone();
        name.push(format!("-thumb-{index}.png"));
        candidate.set_file_name(name);
        if !path_is_occupied(&candidate) {
            return Ok(candidate);
        }
    }
    Err(anyhow!(
        "thumbnail: no unused output name; choose an explicit -o <output-path>"
    ))
}

#[cfg(test)]
mod tests;
