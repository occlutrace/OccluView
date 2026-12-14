//! Load the mesh for one preview scene from a file or a byte slice.
//!
//! Inputs at or below the format's full-fidelity byte budget go to the canonical
//! reader first and larger inputs try the fast thumbnail surrogate first. When
//! the preferred reader yields no mesh, the other reader runs before the error
//! surfaces.

use std::path::Path;

use occluview_core::{Camera, Mesh, Scene, SceneMesh};
use occluview_formats::FormatKind;
use occluview_formats::dispatch::{dispatch_by_kind, read_file};
use occluview_thumbnail::fast_thumb::{
    try_read_fast_thumbnail_mesh_for_kind, try_read_fast_thumbnail_mesh_from_file,
};
use occluview_thumbnail::fidelity::{
    FULL_FIDELITY_FILE_BYTES, full_fidelity_file_bytes, full_fidelity_file_bytes_for_extension,
};
use occluview_thumbnail::thumbnail_format::infer_thumbnail_format;

use crate::ShellError;
use crate::offscreen_factory::shared_shell_offscreen;

use super::PreviewSceneState;
use super::render::prepared_scene_sources;

/// Vertical field of view used to frame a new preview scene, in radians.
const PREVIEW_FOV_RADIANS: f32 = 45.0_f32.to_radians();

impl PreviewSceneState {
    /// Load `path` into a scene; the file length chooses the reader. Returns
    /// `ShellError::Platform` when the metadata cannot be read.
    pub(crate) fn from_file(path: &Path) -> Result<Self, ShellError> {
        let metadata = std::fs::metadata(path).map_err(|error| {
            ShellError::Platform(format!(
                "preview metadata read failed for {}: {error}",
                path.display()
            ))
        })?;
        let mesh = load_preview_mesh_from_file(path, metadata.len())?;
        Self::from_scene(single_mesh_scene(mesh))
    }

    /// Load `bytes`, inferring the format from `extension` and the leading content.
    pub(crate) fn from_bytes(extension: Option<&str>, bytes: &[u8]) -> Result<Self, ShellError> {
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

/// Try the preferred reader first and fall back to the other one on failure or miss.
fn load_preview_mesh(
    prefer_full_fidelity: bool,
    read_full: impl FnOnce() -> Result<Mesh, ShellError>,
    read_fast: impl FnOnce() -> Option<Mesh>,
) -> Result<Mesh, ShellError> {
    if prefer_full_fidelity {
        return match read_full() {
            Ok(mesh) => Ok(mesh),
            Err(error) => read_fast().ok_or(error),
        };
    }
    match read_fast() {
        Some(mesh) => Ok(mesh),
        None => read_full(),
    }
}

fn load_preview_mesh_from_file(path: &Path, byte_len: u64) -> Result<Mesh, ShellError> {
    load_preview_mesh(
        preview_prefers_full_fidelity_parse(path, byte_len),
        || read_file(path).map_err(ShellError::from),
        || try_read_fast_thumbnail_mesh_from_file(path),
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
        .map(str::to_ascii_lowercase)
        .map_or(FULL_FIDELITY_FILE_BYTES, |extension| {
            full_fidelity_file_bytes_for_extension(&extension)
        });

    byte_len <= limit
}

fn preview_prefers_full_fidelity_kind(kind: FormatKind, byte_len: u64) -> bool {
    byte_len <= full_fidelity_file_bytes(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview_scene::test_support::{
        binary_stl_triangle, noisy_obj_with_early_faces, obj_with_early_faces, valid_obj_tiles,
    };

    #[test]
    fn preview_scene_detects_stream_backed_obj_without_extension() {
        let obj = br"# stream-backed OBJ from Explorer
v 0 0 0 255 220 180
v 1 0 0 255 220 180
v 0 1 0 255 220 180
f 1 2 3
";

        let state = PreviewSceneState::from_bytes(None, obj);

        assert!(
            state.is_ok(),
            "preview streams should use shell format inference for OBJ text instead of falling back to placeholder"
        );
    }

    #[test]
    fn preview_scene_uses_canonical_obj_mesh_inside_fidelity_budget() {
        let obj = valid_obj_tiles(2 * 1024 * 1024);
        assert!(
            obj.len() as u64 <= full_fidelity_file_bytes(FormatKind::Obj),
            "fixture should stay inside preview's full-fidelity OBJ budget"
        );
        let full_mesh = dispatch_by_kind(FormatKind::Obj, &obj)
            .expect("canonical OBJ parser should load valid preview fixture");

        let preview_mesh = load_preview_mesh_from_bytes_kind(FormatKind::Obj, &obj)
            .expect("preview OBJ mesh should load");

        assert_eq!(
            preview_mesh.triangle_count(),
            full_mesh.triangle_count(),
            "valid OBJ live preview should keep full mesh fidelity instead of showing a sparse placeholder-like surrogate"
        );
    }

    #[test]
    fn preview_scene_recovers_800kb_obj_through_fast_surrogate() {
        let obj = obj_with_early_faces(800 * 1024);
        assert!(
            obj.len() >= 800 * 1024,
            "fixture should cover an 800 KiB OBJ; got {} bytes",
            obj.len()
        );
        assert!(
            dispatch_by_kind(FormatKind::Obj, &obj).is_err(),
            "fixture must be beyond the canonical OBJ reader so the surrogate path runs"
        );

        let state = PreviewSceneState::from_bytes(Some("obj"), &obj);

        assert!(
            state.is_ok(),
            "preview should recover OBJ geometry through the fast surrogate before falling back to placeholder"
        );
    }

    #[test]
    fn preview_scene_recovers_noisy_800kb_obj_stream_without_extension_hint() {
        let obj = noisy_obj_with_early_faces(800 * 1024);
        assert!(
            obj.len() >= 800 * 1024,
            "fixture should cover an 800 KiB OBJ; got {} bytes",
            obj.len()
        );
        assert!(
            dispatch_by_kind(FormatKind::Obj, &obj).is_err(),
            "fixture must be beyond the canonical OBJ reader so the surrogate path runs"
        );

        let state = PreviewSceneState::from_bytes(None, &obj);

        assert!(
            state.is_ok(),
            "Explorer preview streams should recover noisy OBJ geometry without relying on a file extension hint"
        );
    }

    #[test]
    fn preview_scene_loads_a_mesh_from_a_file_path() {
        let dir =
            std::env::temp_dir().join(format!("occluview-preview-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("preview temp dir should be created");
        let path = dir.join("triangle.stl");
        std::fs::write(&path, binary_stl_triangle()).expect("STL fixture should be written");

        let state = PreviewSceneState::from_file(&path).expect("preview should load the STL file");

        assert_eq!(
            state.scene.meshes()[0].mesh.triangle_count(),
            1,
            "a file load should keep the single STL triangle"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn from_file_reports_a_missing_path_as_a_platform_error() {
        let path = std::env::temp_dir().join(format!(
            "occluview-preview-missing-{}.stl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        let error = PreviewSceneState::from_file(&path)
            .err()
            .expect("a missing preview file must fail");

        assert!(
            matches!(error, ShellError::Platform(_)),
            "metadata failure should be a platform error: {error:?}"
        );
    }
}
