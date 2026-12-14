use super::*;
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};
use occluview_formats::write::MeshWriteFormat;
use occluview_mesh_edit::{FaceSelection, MeshEditOptions, delete_selected_faces_in_mesh};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod format;
mod naming;
mod pose;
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

fn temp_file(extension: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    std::env::temp_dir().join(format!("occluview-layer-export-{unique}.{extension}"))
}
