//! Mesh editing for `occluview-core` meshes: pure geometry edits and the core adapter.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::panic))]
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
        reason = "tests assert with unwraps and exact float comparisons and build fixtures with bounded casts"
    )
)]

mod bridge_split;
mod cap;
mod holes;
mod model;
mod ops;
mod repair;
pub mod scene;
mod topology;

/// Robust finite-disc CSG fallback for closed triangle meshes.
#[cfg(feature = "robust-csg")]
pub mod robust;

#[cfg(test)]
mod tests;

pub use model::attributes::{copy_surviving_vertices, remap_triangle_indices};

pub use bridge_split::{
    BridgeSplitReport, BridgeSplitRequest, BridgeSplitResult, SurfaceSplitResult, split_bridge,
    split_bridge_surface, validate_bridge_split, validate_bridge_split_part,
    validate_bridge_split_request,
};

pub use ops::component_pick::component_at_triangle;

pub use ops::components::selected_connected_components;

pub use ops::core_adapter::{
    CoreMeshEditResult, CoreMeshRepairResult, SculptSessionBuffers, component_at_triangle_in_mesh,
    crop_mesh_to_selected_faces, delete_selected_faces_in_mesh, fill_holes_in_mesh,
    fill_selected_holes_in_mesh, invert_mesh_orientation, mesh_edit_buffers_from_mesh,
    mesh_from_edit_buffers_like, mesh_from_sculpt_rows_like, mesh_from_sculpt_session_like,
    repair_mesh_in_mesh, selected_connected_components_in_mesh,
};

pub use ops::delete_crop::{crop_to_selected_faces, delete_selected_faces};

pub use model::error::{BridgeSplitError, MeshEditError};

pub use holes::{CLOSE_HOLES_EDGE_CEILING, fill_holes, fill_selected_holes};

pub use ops::normals::recompute_all_normals;

pub use ops::orientation::invert_orientation;

pub use repair::{RepairOptions, RepairReport, RepairResult, repair_mesh};

pub use scene::{LayerSection, SceneSection, SectionCache};

pub use scene::section::{
    ContourSide, SectionError, SectionPlane, SectionPolyline, SectionResult, plane_section,
};

pub use model::types::{
    EditVertex, FaceSelection, GeneratedVertexPolicy, MeshEditAttributePolicy, MeshEditBuffers,
    MeshEditOptions, MeshEditReport, MeshEditResult, MeshEditWarning, MeshTopology,
};

pub use model::validate::{
    validate_face_edit_buffers, validate_mesh_edit_options,
    validate_selection_against_triangle_count, validate_triangle_mesh_data,
};

pub use bridge_split::world_bridge_split::{
    CoreBridgeSplitError, CoreBridgeSplitResult, PreparedBridgeSplitSource,
    bridge_split_mesh_in_world, bridge_split_prepared_mesh_in_world, normalize_bridge_split_input,
    prepare_bridge_split_source,
};
