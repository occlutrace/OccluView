//! Load the mesh for one preview scene from a file or a byte slice.
//! Below the format budget the canonical reader runs first; above it the fast surrogate.

use std::path::Path;

use occluview_core::{Camera, Mesh, Scene, SceneMesh};
use occluview_formats::dispatch::{
    dispatch_by_kind, read_file_bytes_with_limit, read_file_loaded_shaded_with_limit,
};
use occluview_formats::{FormatKind, MeshShading};
use occluview_thumbnail::fast_thumb::{
    try_read_fast_thumbnail_mesh, try_read_fast_thumbnail_mesh_for_kind,
};
use occluview_thumbnail::fidelity::{
    FULL_FIDELITY_FILE_BYTES, full_fidelity_file_bytes, full_fidelity_file_bytes_for_extension,
};
use occluview_thumbnail::render_thumb::{MAX_THUMBNAIL_INPUT_BYTES, thumbnail_mesh_is_renderable};
use occluview_thumbnail::thumbnail_format::infer_thumbnail_format;

use crate::ShellError;
use crate::offscreen_factory::shared_shell_offscreen;

use super::PreviewSceneState;
use super::render::prepared_scene_sources;

/// Vertical field of view for framing a new preview scene, in radians.
const PREVIEW_FOV_RADIANS: f32 = 45.0_f32.to_radians();

impl PreviewSceneState {
    /// Load `path` into a scene; returns `ShellError::Platform` when metadata cannot be read.
    pub(crate) fn from_file(path: &Path) -> Result<Self, ShellError> {
        let metadata = std::fs::metadata(path).map_err(|error| {
            ShellError::Platform(format!("preview metadata read failed: {error}"))
        })?;
        if !metadata.is_file() {
            return Err(ShellError::Platform(
                "preview input is not a regular file".to_string(),
            ));
        }
        if metadata.len() > MAX_THUMBNAIL_INPUT_BYTES as u64 {
            return Err(ShellError::Platform(format!(
                "preview input too large: limit {MAX_THUMBNAIL_INPUT_BYTES} bytes"
            )));
        }
        let mesh = load_preview_mesh_from_file(path, metadata.len())?;
        Self::from_scene(single_mesh_scene(mesh))
    }

    /// Load `bytes`, inferring the format from `extension` and the leading content.
    pub(crate) fn from_bytes(extension: Option<&str>, bytes: &[u8]) -> Result<Self, ShellError> {
        if bytes.len() > MAX_THUMBNAIL_INPUT_BYTES {
            return Err(ShellError::Platform(format!(
                "preview input too large: limit {MAX_THUMBNAIL_INPUT_BYTES} bytes"
            )));
        }
        let kind = infer_thumbnail_format(extension, bytes)?;
        let mesh = load_preview_mesh_from_bytes_kind(kind, bytes)?;
        Self::from_scene(single_mesh_scene(mesh))
    }

    fn from_scene(scene: Scene) -> Result<Self, ShellError> {
        #[cfg(test)]
        let _guard = occluview_core::test_support::acquire_render_test_guard("shell");

        let bbox = scene.bbox();
        let camera = Camera::default().frame_occlusal(bbox, PREVIEW_FOV_RADIANS);
        let offscreen = shared_shell_offscreen()?;
        let prepared_scene = offscreen.prepare_scene(&prepared_scene_sources(&scene));
        Ok(Self {
            scene,
            camera,
            offscreen,
            prepared_scene,
        })
    }
}

fn single_mesh_scene(mesh: Mesh) -> Scene {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    scene
}

fn load_preview_mesh(
    prefer_full_fidelity: bool,
    read_full: impl FnOnce() -> Result<Mesh, ShellError>,
    read_fast: impl FnOnce() -> Option<Mesh>,
) -> Result<Mesh, ShellError> {
    if prefer_full_fidelity {
        match read_full() {
            Ok(mesh) if thumbnail_mesh_is_renderable(&mesh) => return Ok(mesh),
            full_result => {
                if let Some(mesh) = read_fast()
                    && thumbnail_mesh_is_renderable(&mesh)
                {
                    return Ok(mesh);
                }
                return match full_result {
                    Ok(_) => Err(non_renderable_preview_error()),
                    Err(error) => Err(error),
                };
            }
        }
    }
    if let Some(mesh) = read_fast()
        && thumbnail_mesh_is_renderable(&mesh)
    {
        return Ok(mesh);
    }
    let mesh = read_full()?;
    if thumbnail_mesh_is_renderable(&mesh) {
        Ok(mesh)
    } else {
        Err(non_renderable_preview_error())
    }
}

fn non_renderable_preview_error() -> ShellError {
    ShellError::Platform("preview input has no renderable geometry".to_string())
}

fn load_preview_mesh_from_file(path: &Path, byte_len: u64) -> Result<Mesh, ShellError> {
    load_preview_mesh(
        preview_prefers_full_fidelity_parse(path, byte_len),
        || {
            read_file_loaded_shaded_with_limit(
                path,
                MeshShading::Reconstructed,
                MAX_THUMBNAIL_INPUT_BYTES as u64,
            )
            .map(|loaded| loaded.mesh)
            .map_err(ShellError::from)
        },
        || {
            let bytes = read_file_bytes_with_limit(path, MAX_THUMBNAIL_INPUT_BYTES as u64).ok()?;
            try_read_fast_thumbnail_mesh(Some(bytes.extension()), bytes.as_slice())
        },
    )
}

fn load_preview_mesh_from_bytes_kind(kind: FormatKind, bytes: &[u8]) -> Result<Mesh, ShellError> {
    load_preview_mesh(
        preview_prefers_full_fidelity_kind(kind, bytes.len() as u64),
        || dispatch_by_kind(kind, bytes).map_err(ShellError::from),
        || try_read_fast_thumbnail_mesh_for_kind(kind, bytes),
    )
}

fn preview_prefers_full_fidelity_parse(path: &Path, byte_len: u64) -> bool {
    let limit = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map_or(
            FULL_FIDELITY_FILE_BYTES,
            full_fidelity_file_bytes_for_extension,
        );

    byte_len <= limit
}

fn preview_prefers_full_fidelity_kind(kind: FormatKind, byte_len: u64) -> bool {
    byte_len <= full_fidelity_file_bytes(kind)
}

#[cfg(test)]
mod tests;
