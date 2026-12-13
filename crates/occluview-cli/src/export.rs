#![cfg_attr(test, allow(clippy::expect_used))]

use anyhow::{Context, Result, bail};
use occluview_formats::dispatch::read_file;
use occluview_formats::write::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, MeshWriteWarning, write_mesh_overwrite,
};
use occluview_mesh_edit::{
    CLOSE_HOLES_EDGE_CEILING, MeshEditOptions, MeshEditReport, fill_holes_in_mesh,
};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Load a mesh (STL loads as a triangle soup), run the whole-mesh Close Holes
/// pipeline that the app's button uses, and write the closed result.
///
/// Returns the kernel's edit report so the caller can print counts.
pub(crate) fn close_holes_file(
    input: &Path,
    output: &Path,
    limit_mm: Option<f32>,
) -> Result<(MeshEditReport, MeshWriteReport)> {
    let mesh = read_file(input).with_context(|| format!("loading {}", input.display()))?;
    let format = ExportFormat::from_output_path(output, "close-holes")?;

    // Match the app's button: only the mm-limited branch raises
    // `max_boundary_loop`; a whole-mesh fill reads it directly, so no limit keeps
    // the kernel default (8192), and 20000 would close rims the app reports as
    // "Skipped (oversize)". A copy would pin the selection gate's maximum.
    let options = match limit_mm {
        Some(limit_mm) => MeshEditOptions {
            compact_vertices: true,
            max_boundary_loop: CLOSE_HOLES_EDGE_CEILING,
            max_rim_perimeter_mm: Some(limit_mm),
            heal_boundary_rims: true,
            ..MeshEditOptions::default()
        },
        None => MeshEditOptions {
            compact_vertices: true,
            heal_boundary_rims: true,
            ..MeshEditOptions::default()
        },
    };
    let result =
        fill_holes_in_mesh(&mesh, None, options).with_context(|| "closing holes".to_string())?;

    let write_report = write_mesh_overwrite(
        output,
        &result.mesh,
        format.mesh_write_format(),
        MeshWriteOptions::default(),
    )
    .with_context(|| format!("writing {}", output.display()))?;
    Ok((result.report, write_report))
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum ExportFormat {
    Obj,
    Ply,
    Stl,
}

impl ExportFormat {
    pub(crate) fn from_output_path(path: &Path, verb: &str) -> Result<Self> {
        let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
            bail!(
                "{verb}: output path {} has no extension; use .stl, .ply, or .obj",
                path.display()
            );
        };

        match extension.to_ascii_lowercase().as_str() {
            "obj" => Ok(Self::Obj),
            "ply" => Ok(Self::Ply),
            "stl" => Ok(Self::Stl),
            other => bail!("{verb}: unsupported output format .{other}; use .stl, .ply, or .obj"),
        }
    }

    fn mesh_write_format(self) -> MeshWriteFormat {
        match self {
            Self::Obj => MeshWriteFormat::Obj,
            Self::Ply => MeshWriteFormat::PlyBinaryLittleEndian,
            Self::Stl => MeshWriteFormat::StlBinary,
        }
    }
}

pub(crate) fn convert_file(input: &Path, output: &Path) -> Result<(ExportFormat, MeshWriteReport)> {
    let mesh = read_file(input).with_context(|| format!("loading {}", input.display()))?;
    let format = ExportFormat::from_output_path(output, "convert")?;
    let report = write_mesh_overwrite(
        output,
        &mesh,
        format.mesh_write_format(),
        MeshWriteOptions::default(),
    )
    .with_context(|| format!("writing {}", output.display()))?;
    Ok((format, report))
}

/// Collapse only adjacent copies of the final extension, so `scan.stl.stl`
/// becomes `scan.stl`; `scan.stl.obj` keeps both.
///
/// Native save dialogs and shell integrations can append their selected filter
/// to an already suffixed name. Every headless writer uses this function, so the
/// output-path contract is shared.
pub(crate) fn normalize_output_path(path: PathBuf) -> PathBuf {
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
    if repeated {
        let mut file_name = base;
        file_name.push(".");
        file_name.push(extension);
        path.with_file_name(file_name)
    } else {
        path
    }
}

/// ASCII case-insensitive comparison of two OS strings.
///
/// Non-Unix targets compare lossy UTF-8, so two distinct non-UTF-8 names can
/// compare equal there.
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

/// Print non-fatal lossy-write warnings on stderr; stdout stays machine-readable.
pub(crate) fn print_write_warnings(report: &MeshWriteReport) {
    for warning in &report.warnings {
        let message = match warning {
            MeshWriteWarning::VertexColorsNotWritten => "vertex colors not included",
            MeshWriteWarning::UvsNotWritten => "UVs not included",
            MeshWriteWarning::TextureImageNotWritten => "texture image not included",
            MeshWriteWarning::VertexAlphaNotWritten => "vertex alpha not included",
        };
        eprintln!("Warning: {message}");
    }
}

#[cfg(test)]
mod tests;
