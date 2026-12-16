//! Error types for mesh edit operations and validation.

use thiserror::Error;

/// Errors raised by the mesh edit kernels and their validation helpers.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum MeshEditError {
    /// The operation requires a triangle mesh, not a point cloud.
    #[error("mesh edit operations do not support point clouds")]
    UnsupportedPointCloud,

    /// A face-selection mask did not match the triangle count.
    #[error("selection length {actual} does not match triangle count {expected}")]
    InvalidSelectionLength {
        /// Triangle count the selection must match.
        expected: usize,
        /// Number of selection entries supplied.
        actual: usize,
    },

    /// Mesh data has invalid counts, indices, or vertex values.
    #[error("malformed mesh: {reason}")]
    MalformedMesh {
        /// Detail identifying the malformed data.
        reason: String,
    },

    /// Edit or repair options are outside their accepted ranges.
    #[error("invalid mesh edit options: {reason}")]
    InvalidOptions {
        /// Detail naming the rejected option value.
        reason: String,
    },
}

/// Errors raised while preparing or executing a bridge split.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum BridgeSplitError {
    /// Wraps a failure from the underlying mesh edit layer.
    #[error(transparent)]
    Mesh(#[from] MeshEditError),

    /// The disc center, normal, kerf, or radius settings are non-finite or out of range.
    #[error("invalid bridge split request: {reason}")]
    InvalidRequest {
        /// Detail naming the rejected request field.
        reason: String,
    },

    /// The mesh has no triangles.
    #[error("bridge split requires a non-empty triangle mesh")]
    EmptyInput,

    /// Input contains zero-area faces.
    #[error("bridge split input contains {faces} degenerate face(s)")]
    DegenerateInput {
        /// Count of zero-area faces found.
        faces: usize,
    },

    /// Input spans more than one connected component.
    #[error("bridge split requires one connected mesh, found {components}")]
    DisconnectedInput {
        /// Number of connected components found.
        components: usize,
    },

    /// The mesh is open, non-manifold, or inconsistently oriented.
    #[error(
        "bridge split requires a closed oriented manifold (boundary edges: {boundary_edges}, non-manifold edges: {non_manifold_edges}, inconsistent edges: {inconsistent_winding_edges}, non-manifold vertices: {non_manifold_vertices})"
    )]
    OpenOrNonManifold {
        /// Edges used by exactly one face.
        boundary_edges: usize,
        /// Edges shared by more than two faces.
        non_manifold_edges: usize,
        /// Edges whose two faces traverse them in the same direction.
        inconsistent_winding_edges: usize,
        /// Vertices whose faces form more than one fan; counted only for a closed
        /// manifold edge mesh.
        non_manifold_vertices: usize,
    },

    /// No mesh geometry lies within the kerf slab around the disc plane.
    #[error("separator disc does not intersect the bridge")]
    NoIntersection,

    /// The mesh does not extend past both kerf-slab faces, or clipping leaves a
    /// side without faces or cut edges.
    #[error("separator disc only touches the bridge; move it farther into the connector")]
    TangentContact,

    /// The required separator radius exceeds the configured ceiling.
    #[error(
        "required separator radius {required_radius_mm:.3} mm exceeds the {max_radius_mm:.3} mm limit"
    )]
    DiscLimitExceeded {
        /// Radius needed to cover the kerf cross-section plus a clearance margin, in millimeters.
        required_radius_mm: f32,
        /// Configured upper bound on the disc radius, in millimeters.
        max_radius_mm: f32,
    },

    /// The selected disc radius is below the radius needed for the cut.
    #[error(
        "separator disc radius {disc_radius_mm:.3} mm is below the {required_radius_mm:.3} mm needed to split the bridge"
    )]
    DiscTooSmall {
        /// Radius selected for the separator disc, in millimeters.
        disc_radius_mm: f32,
        /// Radius needed to cover the kerf cross-section plus a clearance margin, in millimeters.
        required_radius_mm: f32,
    },

    /// The cut rim is malformed or has ambiguous source lineage.
    #[error("damaged bridge split rim: {reason}")]
    DamagedCutRim {
        /// Detail identifying the damaged rim.
        reason: String,
    },

    /// Capping a cut opening failed.
    #[error("bridge split cap failed: {reason}")]
    CapFailed {
        /// Detail describing why the cap could not be built.
        reason: String,
    },

    /// A capped output part failed validation as a non-empty closed oriented manifold.
    #[error("invalid bridge split output {side}: {reason}")]
    InvalidOutput {
        /// Which part failed, such as `Part A` or `Part B`.
        side: &'static str,
        /// Detail from the underlying validation failure.
        reason: String,
    },

    /// Projected separation plus the position tolerance is below the requested kerf.
    #[error("bridge split gap {observed_mm:.4} mm is below requested {requested_mm:.4} mm")]
    SeparationViolation {
        /// Projected gap between the parts along the disc normal, clamped to zero, in millimeters.
        observed_mm: f32,
        /// Minimum gap requested as the kerf, in millimeters.
        requested_mm: f32,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn match_every_mesh_edit_variant(error: &MeshEditError) {
        match error {
            MeshEditError::UnsupportedPointCloud
            | MeshEditError::InvalidSelectionLength { .. }
            | MeshEditError::MalformedMesh { .. }
            | MeshEditError::InvalidOptions { .. } => {}
        }
    }

    fn match_every_bridge_split_variant(error: &BridgeSplitError) {
        match error {
            BridgeSplitError::Mesh(_)
            | BridgeSplitError::InvalidRequest { .. }
            | BridgeSplitError::EmptyInput
            | BridgeSplitError::DegenerateInput { .. }
            | BridgeSplitError::DisconnectedInput { .. }
            | BridgeSplitError::OpenOrNonManifold { .. }
            | BridgeSplitError::NoIntersection
            | BridgeSplitError::TangentContact
            | BridgeSplitError::DiscLimitExceeded { .. }
            | BridgeSplitError::DiscTooSmall { .. }
            | BridgeSplitError::DamagedCutRim { .. }
            | BridgeSplitError::CapFailed { .. }
            | BridgeSplitError::InvalidOutput { .. }
            | BridgeSplitError::SeparationViolation { .. } => {}
        }
    }

    #[test]
    fn every_mesh_edit_error_variant_renders_an_operator_message() {
        let variants = [
            MeshEditError::UnsupportedPointCloud,
            MeshEditError::InvalidSelectionLength {
                expected: 3,
                actual: 2,
            },
            MeshEditError::MalformedMesh {
                reason: "index out of range".to_string(),
            },
            MeshEditError::InvalidOptions {
                reason: "kerf must be positive".to_string(),
            },
        ];
        for variant in &variants {
            match_every_mesh_edit_variant(variant);
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occluview-") && !message.contains("occluview_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }

    #[test]
    fn every_bridge_split_error_variant_renders_an_operator_message() {
        let variants = [
            BridgeSplitError::Mesh(MeshEditError::UnsupportedPointCloud),
            BridgeSplitError::InvalidRequest {
                reason: "kerf must be positive".to_string(),
            },
            BridgeSplitError::EmptyInput,
            BridgeSplitError::DegenerateInput { faces: 1 },
            BridgeSplitError::DisconnectedInput { components: 2 },
            BridgeSplitError::OpenOrNonManifold {
                boundary_edges: 1,
                non_manifold_edges: 2,
                inconsistent_winding_edges: 3,
                non_manifold_vertices: 4,
            },
            BridgeSplitError::NoIntersection,
            BridgeSplitError::TangentContact,
            BridgeSplitError::DiscLimitExceeded {
                required_radius_mm: 2.0,
                max_radius_mm: 1.0,
            },
            BridgeSplitError::DiscTooSmall {
                disc_radius_mm: 1.0,
                required_radius_mm: 2.0,
            },
            BridgeSplitError::DamagedCutRim {
                reason: "open rim".to_string(),
            },
            BridgeSplitError::CapFailed {
                reason: "cap did not close".to_string(),
            },
            BridgeSplitError::InvalidOutput {
                side: "Part A",
                reason: "not manifold".to_string(),
            },
            BridgeSplitError::SeparationViolation {
                observed_mm: 0.1,
                requested_mm: 0.2,
            },
        ];
        for variant in &variants {
            match_every_bridge_split_variant(variant);
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occluview-") && !message.contains("occluview_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }
}
