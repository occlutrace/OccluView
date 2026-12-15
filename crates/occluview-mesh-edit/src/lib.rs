//! Mesh editing for `occluview-core` meshes: pure geometry edits and the core adapter.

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

mod component_pick;
mod components;
mod core_adapter;
mod delete_crop;
mod normals;
mod orientation;
mod repair;
mod types;
mod validate;

mod cap_delaunay;
mod cap_fair;
mod cap_guard;
mod cap_lawson;
mod cap_minweight;
mod cap_refine;
mod cap_support;
mod holes;
mod holes_cleanup;
mod holes_earclip;
mod holes_gate;
mod holes_region;
mod holes_walk;

mod bridge_split;
pub mod scene;
mod section;
mod world_bridge_split;

mod adjacency;
mod attributes;
mod error;
mod numeric;
mod pinch;
mod topology;
mod topology_analysis;

/// Robust finite-disc CSG fallback for closed triangle meshes.
#[cfg(feature = "robust-csg")]
pub mod robust;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod holes_matrix_tests;

#[cfg(test)]
mod holes_socket_tests;

#[cfg(test)]
mod holes_soup_tests;

#[cfg(test)]
mod holes_tests;

pub use attributes::{copy_surviving_vertices, remap_triangle_indices};

pub use bridge_split::{
    split_bridge, split_bridge_surface, validate_bridge_split, validate_bridge_split_part,
    validate_bridge_split_request, BridgeSplitReport, BridgeSplitRequest, BridgeSplitResult,
    SurfaceSplitResult,
};

pub use component_pick::component_at_triangle;

pub use components::selected_connected_components;

pub use core_adapter::{
    component_at_triangle_in_mesh, crop_mesh_to_selected_faces, delete_selected_faces_in_mesh,
    fill_holes_in_mesh, fill_selected_holes_in_mesh, invert_mesh_orientation,
    mesh_edit_buffers_from_mesh, mesh_from_edit_buffers_like, mesh_from_sculpt_session_like,
    repair_mesh_in_mesh, selected_connected_components_in_mesh, CoreMeshEditResult,
    CoreMeshRepairResult, SculptSessionBuffers,
};

pub use delete_crop::{crop_to_selected_faces, delete_selected_faces};

pub use error::{BridgeSplitError, MeshEditError};

pub use holes::{fill_holes, fill_selected_holes, CLOSE_HOLES_EDGE_CEILING};

pub use normals::recompute_all_normals;

pub use orientation::invert_orientation;

pub use repair::{repair_mesh, RepairOptions, RepairReport, RepairResult};

pub use scene::{LayerSection, SceneSection, SectionCache};

pub use section::{plane_section, SectionError, SectionPlane, SectionPolyline, SectionResult};

pub use types::{
    EditVertex, FaceSelection, GeneratedVertexPolicy, MeshEditAttributePolicy, MeshEditBuffers,
    MeshEditOptions, MeshEditReport, MeshEditResult, MeshEditWarning, MeshTopology,
};

pub use validate::{
    validate_face_edit_buffers, validate_mesh_edit_options,
    validate_selection_against_triangle_count, validate_triangle_mesh_data,
};

pub use world_bridge_split::{
    bridge_split_mesh_in_world, bridge_split_prepared_mesh_in_world, normalize_bridge_split_input,
    prepare_bridge_split_source, CoreBridgeSplitError, CoreBridgeSplitResult,
    PreparedBridgeSplitSource,
};
