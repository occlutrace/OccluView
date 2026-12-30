//! Shared layer export test fixtures and declarations for export test modules.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, MeshBuilder, Scene, SceneMesh, SourceUnit, UnitInterpretation, Vertex};
use occluview_formats::write::MeshWriteFormat;
use occluview_mesh_edit::{FaceSelection, MeshEditOptions, delete_selected_faces_in_mesh};

use super::*;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};

mod directory;

mod folder;

mod format;

mod naming;

mod pose;

mod warnings;

mod write;

fn v(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

fn exportable_scene() -> Result<Scene> {
    let mesh = Mesh::new(
        Some("scan".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )?;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    Ok(scene)
}

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn temp_file(extension: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "occluview-layer-export-{}-{}.{extension}",
        std::process::id(),
        TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ))
}
