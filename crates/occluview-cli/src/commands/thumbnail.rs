use anyhow::{Context, Result, anyhow};
use std::ffi::OsString;
use std::path::PathBuf;

use crate::png_output::{implicit_path, normalize_path, write_atomically};
use crate::{take_file_or_usage, take_path_argument, take_utf8_argument};

/// Largest edge length `--size` accepts, in pixels.
const MAX_CLI_THUMBNAIL_SIZE: u16 = 4096;

/// Parse `--size` as a square PNG edge length from 1 to `MAX_CLI_THUMBNAIL_SIZE` pixels.
pub(crate) fn validate_thumbnail_size(arguments: &str) -> Result<u16> {
    let size: u32 = arguments.parse().context("--size must be a number")?;
    if !(1..=u32::from(MAX_CLI_THUMBNAIL_SIZE)).contains(&size) {
        return Err(anyhow!(
            "--size must be between 1 and {MAX_CLI_THUMBNAIL_SIZE} pixels"
        ));
    }
    u16::try_from(size).map_err(|_| anyhow!("--size exceeds the supported range"))
}

/// `thumbnail <file> [-o out.png] [--size N]`
pub(crate) fn cmd_thumbnail(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let Some(file) = take_file_or_usage(args, "thumbnail")? else {
        return Ok(());
    };
    let mut output: Option<PathBuf> = None;
    let mut size: u16 = 256;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(flag @ ("-o" | "--output")) => {
                output = Some(take_path_argument(args, flag)?);
            }
            Some("--size") => {
                size = validate_thumbnail_size(&take_utf8_argument(args, "--size")?)?;
            }
            Some(other) => return Err(anyhow!("unknown flag: {other}")),
            None => return Err(anyhow!("unknown non-UTF-8 flag")),
        }
    }

    let overwrite = output.is_some();
    let out_path = normalize_path(match output {
        Some(path) => path,
        None => implicit_path(&file)?,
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
    // A Bitmap verdict (a render or a placeholder) exits 0; a transient failure
    // writes the placeholder and exits 1.
    let transient = matches!(
        &attempt,
        occluview_thumbnail::ThumbnailAttempt::TransientFailure
    );
    let pixels = attempt.into_pixels_or_placeholder(spec);

    eprintln!("Writing {}...", out_path.display());
    let img = image::RgbaImage::from_raw(u32::from(size), u32::from(size), pixels)
        .ok_or_else(|| anyhow!("failed to create image buffer"))?;
    write_atomically(&out_path, &img, overwrite)
        .with_context(|| format!("writing {}", out_path.display()))?;

    if transient {
        eprintln!(
            "Done: {} (placeholder: this file could not be rendered)",
            out_path.display()
        );
        std::process::exit(1);
    }
    eprintln!("Done: {}", out_path.display());
    std::process::exit(0);
}
