use anyhow::{Context, Result, anyhow};
use occluview_formats::dispatch::{read_file_loaded, read_files};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::{FileArgument, print_usage, take_file_argument};

/// `info <file> [file...]` - print mesh statistics. When multiple files are
/// given, prints per-file stats plus an aggregate scene bbox.
pub(crate) fn cmd_info(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let arguments: Vec<OsString> = args.collect();
    if arguments
        .iter()
        .any(|arg| matches!(arg.to_str(), Some("-h" | "--help")))
    {
        print_usage();
        return Ok(());
    }
    if let Some(flag) = arguments
        .iter()
        .find(|arg| arg.to_str().is_some_and(|value| value.starts_with('-')))
    {
        return Err(anyhow!(
            "info: expected file paths, got the flag {}; the files come first",
            display_os_str(flag)
        ));
    }
    let files: Vec<PathBuf> = arguments.into_iter().map(PathBuf::from).collect();
    if files.is_empty() {
        return Err(anyhow!("info: missing <file> argument"));
    }

    // A single file prints the single-file format.
    if files.len() == 1 {
        return cmd_info_one(&files[0]);
    }

    // Multi-file: per-file summary + scene aggregate.
    let scene = read_files(&files).map_err(|(path, e)| anyhow!("{}: {}", path.display(), e))?;

    for (i, entry) in scene.meshes().iter().enumerate() {
        let mesh = &entry.mesh;
        let bbox = mesh.bbox_uncached();
        let [w, h, d] = bbox.dimensions_mm();
        println!(
            "[{}/{}] {}  verts={} tris={} kind={} units=[{}] bbox={:.1}x{:.1}x{:.1}mm",
            i + 1,
            scene.meshes().len(),
            files
                .get(i)
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            mesh.vertices().len(),
            mesh.triangle_count(),
            if mesh.is_point_cloud() { "cloud" } else { "mesh" },
            entry.import_units(),
            w.as_mm(),
            h.as_mm(),
            d.as_mm(),
        );
    }

    let scene_bbox = scene.bbox();
    if !scene_bbox.is_empty() {
        let [w, h, d] = scene_bbox.dimensions_mm();
        println!(
            "Scene bbox: {:.2} x {:.2} x {:.2} mm  ({})",
            w.as_mm(),
            h.as_mm(),
            d.as_mm(),
            files.len()
        );
    }
    Ok(())
}

/// Single-file info, including a Units line.
fn cmd_info_one(file: &Path) -> Result<()> {
    let loaded = read_file_loaded(file).with_context(|| format!("loading {}", file.display()))?;
    let mesh = &loaded.mesh;

    let bbox = mesh.bbox();
    let [w, h, d] = bbox.dimensions_mm();

    println!("File:       {}", file.display());
    let format = match loaded.kind {
        occluview_formats::FormatKind::Stl => "stl",
        occluview_formats::FormatKind::Ply => "ply",
        occluview_formats::FormatKind::Obj => "obj",
        occluview_formats::FormatKind::Gltf => "glb",
        occluview_formats::FormatKind::Threemf => "3mf",
        occluview_formats::FormatKind::Off => "off",
    };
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
    println!(
        "Bbox:       {:.2} x {:.2} x {:.2} mm",
        w.as_mm(),
        h.as_mm(),
        d.as_mm()
    );
    println!(
        "Bbox range: [{:.2}, {:.2}, {:.2}] .. [{:.2}, {:.2}, {:.2}]",
        bbox.min.x, bbox.min.y, bbox.min.z, bbox.max.x, bbox.max.y, bbox.max.z,
    );
    Ok(())
}

fn display_os_str(arg: &OsStr) -> String {
    arg.to_string_lossy().into_owned()
}
