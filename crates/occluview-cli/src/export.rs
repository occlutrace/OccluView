//! Shared CLI export helpers for conversion and hole closing.

use std::path::Path;

use anyhow::{Context, Result, bail};

use occluview_core::{Mesh, SceneMesh, SourceUnit, UnitConfidence};
use occluview_formats::dispatch::{LoadedMesh, read_file_loaded};
use occluview_formats::units::{GlbScaleRecommendation, recommend_glb_scale};
use occluview_formats::write::{
    MeshWriteFormat, MeshWriteOptions, MeshWriteReport, MeshWriteWarning, write_mesh_overwrite,
};
use occluview_mesh_edit::{
    CLOSE_HOLES_EDGE_CEILING, MeshEditOptions, MeshEditReport, fill_holes_in_mesh,
};

/// Load `input`, close holes, and write `output` in millimeters; `limit_mm` caps the rim
/// perimeter and `units` settles a file whose unit is ambiguous.
pub(crate) fn close_holes_file(
    input: &Path,
    output: &Path,
    limit_mm: Option<f32>,
    units: Option<SourceUnit>,
) -> Result<(MeshEditReport, MeshWriteReport)> {
    let format = ExportFormat::from_output_path(output, "close-holes")?;
    let mesh = read_millimeters(input, "close-holes", units)?;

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

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Obj => "obj",
            Self::Ply => "ply",
            Self::Stl => "stl",
        }
    }
}

/// Load `input` and write it to `output` in millimeters; `units` settles a file whose unit
/// is ambiguous.
pub(crate) fn convert_file(
    input: &Path,
    output: &Path,
    units: Option<SourceUnit>,
) -> Result<(ExportFormat, MeshWriteReport)> {
    let format = ExportFormat::from_output_path(output, "convert")?;
    let mesh = read_millimeters(input, "convert", units)?;
    let report = write_mesh_overwrite(
        output,
        &mesh,
        format.mesh_write_format(),
        MeshWriteOptions::default(),
    )
    .with_context(|| format!("writing {}", output.display()))?;
    Ok((format, report))
}

/// Read a mesh whose coordinates are millimeters, refusing a file that leaves its unit open.
fn read_millimeters(input: &Path, verb: &str, units: Option<SourceUnit>) -> Result<Mesh> {
    let loaded = read_file_loaded(input).with_context(|| format!("loading {}", input.display()))?;
    if loaded.material_color_ignored {
        eprintln!("Warning: OBJ material color not included");
    }
    millimeter_mesh(loaded, units).with_context(|| format!("{verb}: {}", input.display()))
}

fn millimeter_mesh(loaded: LoadedMesh, units: Option<SourceUnit>) -> Result<Mesh> {
    if loaded.units.confidence != UnitConfidence::Ambiguous {
        if units.is_some_and(|unit| unit != SourceUnit::Millimeters) {
            bail!("--units m applies to glTF only; this file is read as millimeters");
        }
        return Ok(loaded.mesh);
    }
    let Some(unit) = units else {
        let extent = loaded.mesh.bbox().size().max_element();
        let hint = match recommend_glb_scale(extent) {
            GlbScaleRecommendation::MetersToMillimeters => "this looks like meters",
            GlbScaleRecommendation::KeepAsMillimeters => "this looks like millimeters",
            GlbScaleRecommendation::Unclear => "the size does not settle it",
        };
        bail!(
            "ambiguous units: glTF declares meters, but scanner exports usually carry \
             millimeters; the largest side is {extent} in file units and {hint}. \
             Pass --units m or --units mm"
        );
    };
    let mut layer = SceneMesh::new(loaded.mesh).with_import_units(loaded.units);
    if !layer.confirm_import_units(unit) {
        bail!("the coordinates do not fit in millimeters");
    }
    Ok(std::sync::Arc::unwrap_or_clone(layer.mesh))
}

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
