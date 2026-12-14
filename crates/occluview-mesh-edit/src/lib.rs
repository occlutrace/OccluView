//! Mesh editing for `occluview-core` meshes: pure geometry edits with their
//! validation, plus the adapter that runs those edits on the core model.
//!
//! Face edits reject point clouds. `delete_selected_faces` and
//! `crop_to_selected_faces` need one selection bit per triangle, `invert_orientation`
//! takes an optional one, and all three recompute normals from the output winding.
//! `fill_holes` and `fill_selected_holes` close boundary loops in indexed triangles;
//! with `heal_boundary_rims` they first weld an STL-style soup. `repair_mesh` runs
//! the repair pipeline, including a rim-fill pass; `split_bridge` cuts a closed
//! oriented manifold with a separator disc. `plane_section` intersects a mesh with a
//! plane into contour polylines, and `scene` does this per visible layer in world
//! space. Kernel coordinates are millimeters in mesh space;
//! `bridge_split_mesh_in_world` interprets its request in world space and returns
//! source-local parts.
//!
//! The `*_in_mesh` functions adapt `occluview_core::Mesh` data. Those that rebuild
//! a mesh keep the source name and the source texture when an output vertex has a
//! non-zero UV; the component queries return indices only. No UI, renderer, or
//! product CAD state.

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
    )
)]

// Edits, selection and reports.
mod component_pick;
mod components;
mod core_adapter;
mod delete_crop;
mod normals;
mod orientation;
mod repair;
mod types;
mod validate;

// Hole filling and boundary-loop capping.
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

// Bridge splitting, plane sections and scene contours.
mod bridge_split;
pub mod scene;
mod section;
mod world_bridge_split;

// Shared topology, buffers and numeric helpers.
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
mod holes_region_tests;

#[cfg(test)]
mod holes_socket_tests;

#[cfg(test)]
mod holes_soup_tests;

#[cfg(test)]
mod holes_tests;

pub use attributes::{copy_surviving_vertices, remap_triangle_indices};

pub use bridge_split::{
    BridgeSplitReport, BridgeSplitRequest, BridgeSplitResult, SurfaceSplitResult, split_bridge,
    split_bridge_surface, validate_bridge_split, validate_bridge_split_part,
    validate_bridge_split_request,
};

pub use component_pick::component_at_triangle;

pub use components::selected_connected_components;

pub use core_adapter::{
    CoreMeshEditResult, CoreMeshRepairResult, SculptSessionBuffers, component_at_triangle_in_mesh,
    crop_mesh_to_selected_faces, delete_selected_faces_in_mesh, fill_holes_in_mesh,
    fill_selected_holes_in_mesh, invert_mesh_orientation, mesh_edit_buffers_from_mesh,
    mesh_from_edit_buffers_like, mesh_from_sculpt_session_like, repair_mesh_in_mesh,
    selected_connected_components_in_mesh,
};

pub use delete_crop::{crop_to_selected_faces, delete_selected_faces};

pub use error::{BridgeSplitError, MeshEditError};

pub use holes::{CLOSE_HOLES_EDGE_CEILING, fill_holes, fill_selected_holes};

pub use normals::recompute_all_normals;

pub use orientation::invert_orientation;

pub use repair::{RepairOptions, RepairReport, RepairResult, repair_mesh};

pub use scene::{LayerSection, SceneSection, SectionCache};

pub use section::{SectionError, SectionPlane, SectionPolyline, SectionResult, plane_section};

pub use types::{
    EditVertex, FaceSelection, GeneratedVertexPolicy, MeshEditAttributePolicy, MeshEditBuffers,
    MeshEditOptions, MeshEditReport, MeshEditResult, MeshEditWarning, MeshTopology,
};

pub use validate::{
    validate_face_edit_buffers, validate_mesh_edit_options,
    validate_selection_against_triangle_count, validate_triangle_mesh_data,
};

pub use world_bridge_split::{
    CoreBridgeSplitError, CoreBridgeSplitResult, PreparedBridgeSplitSource,
    bridge_split_mesh_in_world, bridge_split_prepared_mesh_in_world, normalize_bridge_split_input,
    prepare_bridge_split_source,
};
