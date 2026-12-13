//! Shared helpers for render integration tests.

#![allow(clippy::panic)]

#[cfg(unix)]
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use glam::Vec3;
use occluview_render::{GpuCamera, GpuMeshUniform, RenderDeadline, ThumbnailSpec};

pub(crate) const SIZE: u16 = 64;
pub(crate) const DARK_TEST_BACKGROUND: [f64; 4] = [0.039, 0.039, 0.039, 1.0];

/// Create a private runtime dir and export it as `XDG_RUNTIME_DIR` when unset.
pub(crate) fn ensure_test_runtime_dir() {
    #[cfg(unix)]
    {
        static RUNTIME_DIR: OnceLock<PathBuf> = OnceLock::new();
        let runtime_dir = RUNTIME_DIR.get_or_init(|| {
            let dir = std::env::temp_dir().join("occluview-wgpu-runtime");
            std::fs::create_dir_all(&dir)
                .unwrap_or_else(|error| panic!("create test runtime dir: {error}"));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;

                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
                    .unwrap_or_else(|error| panic!("set test runtime dir permissions: {error}"));
            }
            dir
        });

        if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            std::env::set_var("XDG_RUNTIME_DIR", runtime_dir);
        }
    }
}

pub(crate) fn gpu_test_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    ensure_test_runtime_dir();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .expect("golden-image GPU test lock is not poisoned")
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

pub(crate) fn identity_uniform(tint: [f32; 4], opacity: f32) -> GpuMeshUniform {
    GpuMeshUniform {
        model: [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
        tint,
        opacity,
        has_texture: 0,
        show_orientation: 0,
        show_vertex_colors: 1,
        show_texture: 1,
        measured_map: 0,
        ..GpuMeshUniform::identity()
    }
}
