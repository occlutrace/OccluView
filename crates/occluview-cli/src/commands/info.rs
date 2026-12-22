//! Mesh statistics command and scene bounds summary.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use occluview_core::{SourceUnit, UnitInterpretation};
use occluview_formats::FormatKind;
use occluview_formats::dispatch::{read_file_loaded, read_files_with_formats};

use crate::print_usage;

/// `info <file> [file...]`: print mesh statistics and, for several files, a scene bbox.
pub(crate) fn cmd_info(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let arguments: Vec<OsString> = args.collect();
    if matches!(
        arguments.first().and_then(|arg| arg.to_str()),
        Some("-h" | "--help")
    ) {
        print_usage();
        return Ok(());
    }
    if let Some(flag) = arguments
        .iter()
        .find(|arg| arg.to_str().is_some_and(|value| value.starts_with('-')))
    {
        return Err(anyhow!(
            "info: expected file paths, got the flag {}; the files come first",
            flag.to_string_lossy()
        ));
    }
    let files: Vec<PathBuf> = arguments.into_iter().map(PathBuf::from).collect();
    if files.is_empty() {
        return Err(anyhow!("info: missing <file> argument"));
    }

    if files.len() == 1 {
        return cmd_info_one(&files[0]);
    }

    let (scene, formats) = read_files_with_formats(&files)
        .map_err(|(path, e)| anyhow!("{}: {}", path.display(), e))?;

    for (i, entry) in scene.meshes().iter().enumerate() {
        let mesh = &entry.mesh;
        let bbox = mesh.bbox_uncached();
        let unit = bbox_unit(entry.import_units());
        let format = formats
            .get(i)
            .copied()
            .map(format_label)
            .unwrap_or("unknown");
        let bbox_text = if bbox.is_empty() {
            "empty".to_string()
        } else {
            let [w, h, d] = bbox.dimensions_mm();
            format!("{:.1}x{:.1}x{:.1} {unit}", w.as_mm(), h.as_mm(), d.as_mm())
        };
        println!(
            "[{}/{}] {}  format={format} verts={} tris={} kind={} units=[{}] bbox={bbox_text}",
            i + 1,
            scene.meshes().len(),
            files
                .get(i)
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            mesh.vertices().len(),
            mesh.triangle_count(),
            if mesh.is_point_cloud() {
                "cloud"
            } else {
                "mesh"
            },
            entry.import_units(),
        );
    }

    let scene_bbox = scene.bbox();
    if !scene_bbox.is_empty() {
        let [w, h, d] = scene_bbox.dimensions_mm();
        let mut units = scene
            .meshes()
            .iter()
            .filter(|entry| entry.visible)
            .map(|entry| bbox_unit(entry.import_units()));
        let unit = match units.next() {
            Some(first) if units.all(|unit| unit == first) => first,
            Some(_) => "(mixed units)",
            None => "mm",
        };
        println!(
            "Scene bbox: {:.2} x {:.2} x {:.2} {unit}  ({})",
            w.as_mm(),
            h.as_mm(),
            d.as_mm(),
            files.len()
        );
    }
    Ok(())
}

/// Single-file info with units.
fn cmd_info_one(file: &Path) -> Result<()> {
    let loaded = read_file_loaded(file).with_context(|| format!("loading {}", file.display()))?;
    let mesh = &loaded.mesh;

    let bbox = mesh.bbox();
    let unit = bbox_unit(loaded.units);

    println!("File:       {}", file.display());
    let format = format_label(loaded.kind);
    println!("Format:     {format}");
    println!("Units:      {}", loaded.units);
    println!(
        "Kind:       {}",
        if mesh.is_point_cloud() {
            "point cloud"
        } else {
            "triangle mesh"
        }
    );
    println!("Vertices:   {}", mesh.vertices().len());
    println!("Triangles:  {}", mesh.triangle_count());
    println!(
        "Colors:     {}",
        if mesh.has_vertex_colors() {
            "yes"
        } else {
            "no"
        }
    );
    println!("UVs:        {}", if mesh.has_uvs() { "yes" } else { "no" });
    println!(
        "Texture:    {}",
        if mesh.texture().is_some() {
            "yes"
        } else {
            "no"
        }
    );
    if bbox.is_empty() {
        println!("Bbox:       empty");
    } else {
        let [w, h, d] = bbox.dimensions_mm();
        println!(
            "Bbox:       {:.2} x {:.2} x {:.2} {unit}",
            w.as_mm(),
            h.as_mm(),
            d.as_mm()
        );
        println!(
            "Bbox range: [{:.2}, {:.2}, {:.2}] .. [{:.2}, {:.2}, {:.2}]",
            bbox.min.x, bbox.min.y, bbox.min.z, bbox.max.x, bbox.max.y, bbox.max.z,
        );
    }
    Ok(())
}

/// Short lowercase label for a detected format.
fn format_label(kind: FormatKind) -> &'static str {
    match kind {
        FormatKind::Stl => "stl",
        FormatKind::Ply => "ply",
        FormatKind::Obj => "obj",
        FormatKind::Gltf => "glb",
        FormatKind::Threemf => "3mf",
        FormatKind::Off => "off",
    }
}

/// Bbox suffix; the import policy never scales glTF, so declared meters stay source units.
fn bbox_unit(units: UnitInterpretation) -> &'static str {
    match units.declared {
        SourceUnit::Millimeters | SourceUnit::Unitless => "mm",
        SourceUnit::Meters => "(source units)",
    }
}
