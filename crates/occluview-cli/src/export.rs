use std::path::Path;

use anyhow::{Context, Result, bail};

use occluview_formats::dispatch::read_file;
use occluview_formats::write::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, MeshWriteWarning, write_mesh_overwrite,
};
use occluview_mesh_edit::{
    CLOSE_HOLES_EDGE_CEILING, MeshEditOptions, MeshEditReport, fill_holes_in_mesh,
};

/// Load `input`, close holes, and write `output`; `limit_mm` caps the rim perimeter.
pub(crate) fn close_holes_file(
    input: &Path,
    output: &Path,
    limit_mm: Option<f32>,
) -> Result<(MeshEditReport, MeshWriteReport)> {
    let format = ExportFormat::from_output_path(output, "close-holes")?;
    let mesh = read_file(input).with_context(|| format!("loading {}", input.display()))?;

    let mut options = MeshEditOptions {
        compact_vertices: true,
        heal_boundary_rims: true,
        max_rim_perimeter_mm: limit_mm,
        ..MeshEditOptions::default()
    };
    if limit_mm.is_some() {
        options.max_boundary_loop = CLOSE_HOLES_EDGE_CEILING;
    }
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

/// Output container format selected by the output path extension.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum ExportFormat {
    Obj,
    Ply,
    Stl,
}

impl ExportFormat {
    fn from_output_path(path: &Path, verb: &str) -> Result<Self> {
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

    /// Lowercase extension without the dot that names this format.
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Obj => "obj",
            Self::Ply => "ply",
            Self::Stl => "stl",
        }
    }
}

/// Read `input` and write it to `output` in the format named by the output extension.
pub(crate) fn convert_file(input: &Path, output: &Path) -> Result<(ExportFormat, MeshWriteReport)> {
    let format = ExportFormat::from_output_path(output, "convert")?;
    let mesh = read_file(input).with_context(|| format!("loading {}", input.display()))?;
    let report = write_mesh_overwrite(
        output,
        &mesh,
        format.mesh_write_format(),
        MeshWriteOptions::default(),
    )
    .with_context(|| format!("writing {}", output.display()))?;
    Ok((format, report))
}

/// Print one stderr line for each attribute the writer dropped.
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
