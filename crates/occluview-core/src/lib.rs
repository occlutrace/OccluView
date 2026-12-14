//! Units, math, mesh, scene and camera logic for OccluView.
//!
//! Lengths are in millimeters; the world frame is right-handed with +Y up. Triangle meshes validate their index buffer against the vertex count on construction; point clouds hold vertices only. Bounds and the lazy picking tree are stored in `Arc<OnceLock<_>>` cells shared by clones; the principal frame is an optional value stored on the mesh and copied with it.
//! Default-feature production code performs no I/O, GPU access or platform calls. The `test-support` feature exposes fixtures under [`test_support`].

#![cfg_attr(not(test), deny(clippy::panic))]
#![forbid(unsafe_code)]
// Test code may use unwrap, expect, panic and numeric casts.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::float_cmp,
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_lossless,
        clippy::cast_possible_wrap,
    )
)]

pub mod bbox;
pub mod camera;
pub mod error;
pub mod mesh;
pub mod scene;
pub mod units;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use bbox::Aabb;
pub use camera::{
    orbit_delta_from_pointer_motion, zoom_factor_from_scroll, Camera, CameraAxisView, CameraPreset,
    CameraProjection, BBOX_FRAME_FILL, MIN_ORTHOGRAPHIC_HEIGHT_MM,
};
pub use error::CoreError;
pub use mesh::{
    accumulate_smooth_normals, LiveRayPick, Mesh, MeshBuilder, MeshKind, MeshTexture,
    PrincipalFrame, Vertex,
};
pub use scene::{
    OverlayKind, Scene, SceneMesh, SceneMeshId, ScenePickHit, DEFAULT_UNTEXTURED_MESH_TINT,
};
pub use units::{Millimeters, SourceUnit, UnitConfidence, UnitInterpretation};
