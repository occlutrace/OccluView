use anyhow::{Context, Result, anyhow};
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::export;
use crate::{FileArgument, print_usage, take_file_argument, take_path_argument, take_utf8_argument};

const MAX_CLI_THUMBNAIL_SIZE: u16 = 4096;

pub(crate) fn validate_thumbnail_size(arguments: &str) -> Result<u16> {
    let size: u32 = arguments.parse().context("--size must be a number")?;
    if !(1..=u32::from(MAX_CLI_THUMBNAIL_SIZE)).contains(&size) {
        return Err(anyhow!(
            "--size must be between 1 and {MAX_CLI_THUMBNAIL_SIZE} pixels"
        ));
    }
    u16::try_from(size).map_err(|_| anyhow!("--size exceeds the supported range"))
}

pub(crate) fn normalize_thumbnail_output_path(path: PathBuf) -> Result<PathBuf> {
    let path = export::normalize_output_path(path);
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

/// `thumbnail <file> [-o out.png] [--size N]`
pub(crate) fn cmd_thumbnail(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let file: PathBuf = match take_file_argument(args, "thumbnail")? {
        FileArgument::Help => {
            print_usage();
            return Ok(());
        }
        FileArgument::Path(path) => path,
    };
    let mut output: Option<PathBuf> = None;
    let mut size: u16 = 256;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-o" | "--output") => {
                output = Some(take_path_argument(args, "-o")?);
            }
            Some("--size") => {
                size = validate_thumbnail_size(&take_utf8_argument(args, "--size")?)?;
            }
            Some(other) => return Err(anyhow!("unknown flag: {other}")),
            None => return Err(anyhow!("unknown non-UTF-8 flag")),
        }
    }

    let overwrite = output.is_some();
    let out_path = normalize_thumbnail_output_path(match output {
        Some(path) => path,
        None => implicit_thumbnail_path(&file)?,
    })?;

    eprintln!("Rendering {size}x{size} thumbnail...");
    let spec = occluview_render::ThumbnailSpec {
        size_px: size,
        ..Default::default()
    };
    let attempt = occluview_thumbnail::try_render_thumbnail_file(
        &file,
        spec,
        std::time::Duration::from_secs(15),
    );
    // A missing or unopenable supported input, an I/O error, or a timeout exits
    // non-zero. Non-transient verdicts (corrupt, unsupported, oversize, a
    // directory) write a placeholder PNG and exit zero, so a script must use the
    // exit code, not the image, to tell a failure from a verdict.
    let rendered = match attempt {
        occluview_thumbnail::ThumbnailAttempt::Bitmap(pixels) => Some(pixels),
        occluview_thumbnail::ThumbnailAttempt::TransientFailure => None,
    };

    let pixels = rendered
        .clone()
        .unwrap_or_else(|| occluview_thumbnail::placeholder_thumbnail(spec));

    eprintln!("Writing {}...", out_path.display());
    let img = image::RgbaImage::from_raw(u32::from(size), u32::from(size), pixels)
        .ok_or_else(|| anyhow!("failed to create image buffer"))?;
    write_thumbnail_atomically(&out_path, &img, overwrite)
        .with_context(|| format!("writing {}", out_path.display()))?;

    if rendered.is_none() {
        eprintln!(
            "Done: {} (placeholder: this file could not be rendered)",
            out_path.display()
        );
        std::process::exit(1);
    }
    eprintln!("Done: {}", out_path.display());
    std::process::exit(0);
}

static NEXT_THUMBNAIL_TEMP_ID: AtomicU64 = AtomicU64::new(0);

pub(crate) fn write_thumbnail_atomically(
    path: &Path,
    image: &image::RgbaImage,
    overwrite: bool,
) -> Result<()> {
    // Follow symlinks so the linked file receives the image instead of being
    // replaced.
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
    let (temporary, file) = reserve_thumbnail_temp(parent, file_name)?;
    let result = (|| -> Result<()> {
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
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    let published = if overwrite {
        replace_thumbnail_file::replace(&temporary, path)
    } else {
        // Both files are in the same directory. A hard link publishes the
        // complete PNG atomically and fails if any destination already exists.
        // Filesystems without hard links refuse rather than overwrite a scan's atlas.
        std::fs::hard_link(&temporary, path)
    };
    if let Err(error) = published {
        let _ = std::fs::remove_file(&temporary);
        return Err(error.into());
    }
    if !overwrite {
        let _ = std::fs::remove_file(&temporary);
    }
    Ok(())
}

fn reserve_thumbnail_temp(parent: &Path, file_name: &OsStr) -> Result<(PathBuf, File)> {
    for _ in 0..16 {
        let id = NEXT_THUMBNAIL_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = OsString::from(".");
        temporary_name.push(file_name);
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
mod replace_thumbnail_file {
    use std::path::Path;

    pub(super) fn replace(temporary: &Path, destination: &Path) -> std::io::Result<()> {
        std::fs::rename(temporary, destination)
    }
}

// Windows `rename` fails when the destination exists, so replacement goes
// through `MoveFileExW`. This module is the crate's FFI boundary and the only
// place the crate's `unsafe_code` gate is relaxed.
#[cfg(windows)]
mod replace_thumbnail_file {
    #![allow(unsafe_code)]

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
        // SAFETY: both paths are NUL-terminated wide strings that outlive the
        // call, and `MoveFileExW` only reads them.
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

/// Where a thumbnail goes when the operator named no output.
///
/// `<scan>.png` is the name a PLY or OBJ names as its own texture, so writing a
/// thumbnail there would replace the scan's image with a picture of the scan. An
/// occupied name is therefore stepped aside; only an explicit `-o` replaces a
/// file the operator chose by name.
pub(crate) fn implicit_thumbnail_path(file: &Path) -> Result<PathBuf> {
    let mut path = file.to_path_buf();
    path.set_extension("png");
    // The writer collapses a repeated terminal extension (`scan.png.stl` ->
    // `scan.png`), so the name to check is the one that will be written, not
    // the one before that collapse.
    path = export::normalize_output_path(path);
    if !path.exists() {
        return Ok(path);
    }
    let stem = path.file_stem().map_or_else(
        || "thumbnail".to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    // Keep stepping: an occupied `scan-thumb.png` is a file the operator never
    // named, and a numbered suffix avoids collisions; publication also refuses
    // a file created after this check.
    let mut candidate = path.clone();
    candidate.set_file_name(format!("{stem}-thumb.png"));
    if !candidate.exists() {
        return Ok(candidate);
    }
    for index in 2..1000u32 {
        candidate.set_file_name(format!("{stem}-thumb-{index}.png"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(anyhow!(
        "thumbnail: no unused output name; choose an explicit -o <output-path>"
    ))
}
