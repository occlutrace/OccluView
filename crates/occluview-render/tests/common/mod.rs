//! Shared helpers for render integration tests.

#![allow(clippy::panic)]

#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{
    GpuCamera, GpuMeshUniform, PreparedSceneSource, RenderDeadline, ThumbnailSpec,
};

pub(crate) const SIZE: u16 = 64;

pub(crate) const DARK_TEST_BACKGROUND: [f64; 4] = [0.039, 0.039, 0.039, 1.0];

pub(crate) fn ensure_test_runtime_dir() {
    #[cfg(unix)]
    {
        static RUNTIME_DIR: OnceLock<PathBuf> = OnceLock::new();
        let dir = std::env::temp_dir().join("occluview-wgpu-runtime");
        refuse_symlinked_runtime_dir(&dir);
        let runtime_dir = RUNTIME_DIR.get_or_init(|| {
            create_private_runtime_dir(&dir);
            dir
        });

        if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            std::env::set_var("XDG_RUNTIME_DIR", runtime_dir);
        }
    }
}

#[cfg(unix)]
fn refuse_symlinked_runtime_dir(dir: &Path) {
    if std::fs::symlink_metadata(dir).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        panic!("{dir:?} is a symlink; refusing to use it as the test runtime dir");
    }
}

/// Create `dir` with mode `0o700` from the start.
#[cfg(unix)]
fn create_private_runtime_dir(dir: &Path) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            refuse_symlinked_runtime_dir(dir);
        }
        Err(error) => panic!("create test runtime dir: {error}"),
    }
    let metadata = std::fs::symlink_metadata(dir)
        .unwrap_or_else(|error| panic!("read test runtime dir metadata: {error}"));
    if !metadata.is_dir() {
        panic!("{dir:?} exists and is not a directory");
    }
    let mode = metadata.permissions().mode() & 0o777;
    if mode != 0o700 {
        panic!("{dir:?} has mode {mode:o}, refusing to use it as the test runtime dir");
    }
}

pub(crate) fn gpu_test_lock() -> MutexGuard<'static, ()> {
    gpu_test_lock_for("golden-image GPU test lock is not poisoned")
}

/// Serialize GPU tests in one test binary; `message` names the poisoning failure.
pub(crate) fn gpu_test_lock_for(message: &'static str) -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    ensure_test_runtime_dir();
    LOCK.get_or_init(|| Mutex::new(())).lock().expect(message)
}

pub(crate) fn test_render_deadline() -> RenderDeadline {
    RenderDeadline::after(Duration::from_secs(5))
}

pub(crate) fn dark_thumbnail_spec() -> ThumbnailSpec {
    ThumbnailSpec {
        size_px: SIZE,
        background: DARK_TEST_BACKGROUND,
    }
}

pub(crate) fn point_cloud_mesh() -> Mesh {
    let mut builder = MeshBuilder::new();
    for (x, y) in [
        (-0.5, -0.5),
        (0.5, -0.5),
        (0.0, 0.5),
        (-0.3, 0.0),
        (0.3, 0.0),
    ] {
        builder.push_vertex(Vertex::at(Vec3::new(x, y, 0.0)).with_normal(Vec3::Z));
    }
    builder.as_point_cloud().build().expect("valid point cloud")
}

pub(crate) fn dome_mesh(ring: usize, color_at: impl Fn(usize) -> [u8; 4]) -> Mesh {
    let mut builder = MeshBuilder::new();
    let apex = builder.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.0, 0.45))
            .with_normal(Vec3::Z)
            .with_color(color_at(ring / 2)),
    );
    let rim: Vec<u32> = (0..ring)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let angle = std::f32::consts::TAU * step as f32 / ring as f32;
            let position = Vec3::new(0.6 * angle.cos(), 0.6 * angle.sin(), 0.0);
            builder.push_vertex(
                Vertex::at(position)
                    .with_normal((position + Vec3::Z * 0.35).normalize())
                    .with_color(color_at(step)),
            )
        })
        .collect();
    for step in 0..ring {
        builder.push_triangle(apex, rim[step], rim[(step + 1) % ring]);
    }
    builder.build().expect("valid dome mesh")
}

pub(crate) fn colored_dome_mesh(color: [u8; 4]) -> Mesh {
    dome_mesh(12, |_| color)
}

pub(crate) fn textured_triangle_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let a = b.push_vertex(
        Vertex::at(Vec3::new(-0.5, -0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_uv([0.0, 0.0]),
    );
    let c = b.push_vertex(
        Vertex::at(Vec3::new(0.5, -0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_uv([1.0, 0.0]),
    );
    let d = b.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_uv([0.5, 1.0]),
    );
    b.push_triangle(a, c, d);
    b.build().expect("valid textured mesh")
}

pub(crate) fn camera_looking_at_origin() -> GpuCamera {
    let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(45.0_f32.to_radians(), 1.0, 0.1, 100.0);
    GpuCamera::new(
        view,
        proj,
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(0.0, 0.0, 2.0),
    )
}

pub(crate) fn camera_at(eye_z: f32) -> GpuCamera {
    let eye = Vec3::new(0.0, 0.0, eye_z);
    let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(
        45.0_f32.to_radians(),
        96.0 / 64.0,
        0.1,
        100.0,
    );
    GpuCamera::new(view, proj, Vec3::new(0.0, 0.0, eye_z.signum()), eye)
}

pub(crate) fn identity_uniform(tint: [f32; 4], opacity: f32) -> GpuMeshUniform {
    GpuMeshUniform {
        tint,
        opacity,
        ..GpuMeshUniform::identity()
    }
}

/// Source for `mesh` with the studio tint used by most prepared-scene tests.
pub(crate) fn studio_source(mesh: &Mesh) -> PreparedSceneSource<'_> {
    PreparedSceneSource {
        mesh,
        uniform: identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0),
        visible: true,
        wireframe: false,
        contact: None,
    }
}

pub(crate) fn pixel_at(pixels: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
    let start = (y * width + x) * 4;
    &pixels[start..start + 4]
}

pub(crate) fn count_lit_pixels(pixels: &[u8]) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 50 || pixel[1] > 50 || pixel[2] > 50)
        .count()
}

pub(crate) fn pixel_luma(pixel: &[u8]) -> i32 {
    i32::from(pixel[0]) + i32::from(pixel[1]) + i32::from(pixel[2])
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::expect_used)]

    use std::os::unix::fs::PermissionsExt;

    use super::{create_private_runtime_dir, refuse_symlinked_runtime_dir};

    #[test]
    fn a_symlinked_test_runtime_dir_is_refused_without_touching_the_target() {
        let unique = format!("occluview-runtime-symlink-{}", std::process::id());
        let victim = std::env::temp_dir().join(format!("{unique}-victim"));
        let link = std::env::temp_dir().join(format!("{unique}-link"));
        std::fs::create_dir_all(&victim).expect("create victim dir");
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o750))
            .expect("set victim mode");
        std::os::unix::fs::symlink(&victim, &link).expect("create symlink");

        let outcome = std::panic::catch_unwind(|| refuse_symlinked_runtime_dir(&link));
        let mode = std::fs::metadata(&victim)
            .expect("read victim metadata")
            .permissions()
            .mode()
            & 0o777;
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir(&victim);

        assert!(outcome.is_err(), "a symlinked runtime dir must be refused");
        assert_eq!(mode, 0o750, "the symlink target must keep its mode");
    }

    #[test]
    fn create_private_runtime_dir_refuses_a_symlink_without_chmodding_the_target() {
        let unique = format!("occluview-runtime-create-symlink-{}", std::process::id());
        let victim = std::env::temp_dir().join(format!("{unique}-victim"));
        let link = std::env::temp_dir().join(format!("{unique}-link"));
        std::fs::create_dir_all(&victim).expect("create victim dir");
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o750))
            .expect("set victim mode");
        std::os::unix::fs::symlink(&victim, &link).expect("create symlink");

        let outcome = std::panic::catch_unwind(|| create_private_runtime_dir(&link));
        let mode = std::fs::metadata(&victim)
            .expect("read victim metadata")
            .permissions()
            .mode()
            & 0o777;
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir(&victim);

        assert!(outcome.is_err(), "a symlinked runtime dir must be refused");
        assert_eq!(mode, 0o750, "the symlink target must keep its mode");
    }

    #[test]
    fn create_private_runtime_dir_refuses_an_existing_directory_that_is_not_private() {
        let unique = format!("occluview-runtime-mode-{}", std::process::id());
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir).expect("create test dir");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750))
            .expect("set test dir mode");
        let outcome = std::panic::catch_unwind(|| create_private_runtime_dir(&dir));
        let mode = std::fs::metadata(&dir)
            .expect("read test dir metadata")
            .permissions()
            .mode()
            & 0o777;
        let _ = std::fs::remove_dir(&dir);
        assert!(outcome.is_err(), "a non-private runtime dir must be refused");
        assert_eq!(mode, 0o750, "the existing directory must keep its mode");
    }
}
