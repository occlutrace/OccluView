//! Units, math, mesh, scene and camera logic for OccluView.
//! Lengths are in millimeters; +Y is up; production code performs no I/O or platform calls.

#![cfg_attr(not(test), deny(clippy::panic))]
#![forbid(unsafe_code)]
// Test code may unwrap, panic and cast.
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
        reason = "unit tests may unwrap, panic, compare exact values and cast small test counts"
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
pub use mesh::{LiveRayPick, Mesh, MeshBuilder, MeshKind, MeshTexture, PrincipalFrame, Vertex};
pub use scene::{
    OverlayKind, Scene, SceneMesh, SceneMeshId, ScenePickHit, DEFAULT_UNTEXTURED_MESH_TINT,
};
pub use units::{Millimeters, SourceUnit, UnitConfidence, UnitInterpretation};
