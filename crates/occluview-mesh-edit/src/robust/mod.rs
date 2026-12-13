//! Robust finite-disc CSG fallback: subtract a cylinder from a closed solid.

use thiserror::Error;

/// An indexed `f64` triangle mesh. Closedness is checked by preparation.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMesh {
    /// Vertex positions in millimetres.
    pub positions: Vec<[f64; 3]>,
    /// Triangle vertex indices, three per triangle.
    pub indices: Vec<u64>,
}

/// Triangle mesh of one physical component produced by a split; positions are in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMeshPart {
    /// Vertex positions in millimetres.
    pub positions: Vec<[f64; 3]>,
    /// Triangle vertex indices, three per triangle.
    pub indices: Vec<u64>,
}

/// Physical component and cut-loop counts for the two parts of a split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RobustSplitReport {
    /// Number of connected components merged into Part A.
    pub part_a_physical_components: usize,
    /// Number of connected components merged into Part B.
    pub part_b_physical_components: usize,
    /// Cap boundary loops summed over the Part A components.
    pub part_a_cut_loops: usize,
    /// Cap boundary loops summed over the Part B components.
    pub part_b_cut_loops: usize,
}

/// Two logical parts left after removing a finite cylindrical separator disc.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustSplit {
    /// Geometry on the side the disc normal points towards.
    pub part_a: RobustMeshPart,
    /// Geometry on the side opposite the disc normal.
    pub part_b: RobustMeshPart,
    /// Component and cut-loop counts for both parts.
    pub report: RobustSplitReport,
}

/// Finite separator geometry in world space, in millimetres.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SeparatorDisc {
    /// Disc center in world space, in millimetres.
    pub center: [f64; 3],
    /// Direction from Part B towards Part A; normalized by the split operations.
    pub normal: [f64; 3],
    /// Removed slab thickness in millimetres, centered on the disc plane.
    pub kerf_mm: f64,
    /// Disc radius in millimetres.
    pub radius_mm: f64,
}

/// Failure of finite cylindrical-disc subtraction.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum RobustCsgError {
    /// A supplied mesh, placement, or separator value is unusable.
    #[error("invalid robust CSG input: {reason}")]
    InvalidInput {
        /// What is wrong with the input.
        reason: String,
    },
    /// The native kernel failed or returned malformed geometry.
    #[error("robust CSG kernel failed: {reason}")]
    Kernel {
        /// Kernel status or conversion failure message.
        reason: String,
    },
    /// The cut did not produce the required physical components.
    #[error("robust CSG did not yield the required physical components: {components}")]
    UnexpectedComponents {
        /// Number of components the cut produced.
        components: usize,
    },
    /// The disc removes no material, so no cut exists.
    #[error("separator disc misses the prepared solid or only touches it")]
    SeparatorMiss,
    /// One physical component reaches both sides of the removed slab.
    #[error("physical result component {component} spans the separator kerf")]
    KerfSpanningComponent {
        /// Index of the offending component in result order.
        component: usize,
    },
    /// Geometry enters the inset clearance cylinder around the separator.
    #[error("result mesh intersects the interior of the separator clearance")]
    SeparatorClearanceLost,
    /// An inward shell cannot be paired with exactly one containing solid.
    #[error("inward shell {shell} is not supported by the robust prepared-solid slice: {reason}")]
    AmbiguousShellWinding {
        /// Index of the shell among the prepared shells.
        shell: usize,
        /// Why the shell is unsupported.
        reason: String,
    },
    /// The placement transform is singular, ill-conditioned, or maps to non-finite positions.
    #[error("invalid robust CSG placement transform: {reason}")]
    InvalidTransform {
        /// What is wrong with the transform.
        reason: String,
    },
}

pub(crate) fn invalid_input(reason: &str) -> RobustCsgError {
    RobustCsgError::InvalidInput {
        reason: reason.to_string(),
    }
}

pub(crate) fn kernel_error(error: impl std::fmt::Display) -> RobustCsgError {
    RobustCsgError::Kernel {
        reason: error.to_string(),
    }
}

pub(crate) fn flatten_positions(positions: &[[f64; 3]]) -> Vec<f64> {
    positions
        .iter()
        .flat_map(|position| position.iter().copied())
        .collect()
}

/// Axis-aligned bounds; empty input yields `(+inf, -inf)` in every axis.
pub(crate) fn position_bounds(positions: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    positions.iter().fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(minimum, maximum), &position| {
            (
                [
                    minimum[0].min(position[0]),
                    minimum[1].min(position[1]),
                    minimum[2].min(position[2]),
                ],
                [
                    maximum[0].max(position[0]),
                    maximum[1].max(position[1]),
                    maximum[2].max(position[2]),
                ],
            )
        },
    )
}

mod disc_split;
mod fan_pairing;
mod native_mesh;
mod placement;
mod prepared_solid;
mod shell_recovery;
mod solid_compose;

pub use disc_split::{
    normalize_closed_mesh, split_prepared_with_separator_disc, split_with_separator_disc,
    validate_separator_clearance,
};
pub use prepared_solid::{prepare_robust_solid, PreparedRobustSolid};

#[cfg(test)]
mod error_contract {
    use super::*;

    fn variant_name(error: &RobustCsgError) -> &'static str {
        match error {
            RobustCsgError::InvalidInput { .. } => "InvalidInput",
            RobustCsgError::Kernel { .. } => "Kernel",
            RobustCsgError::UnexpectedComponents { .. } => "UnexpectedComponents",
            RobustCsgError::SeparatorMiss => "SeparatorMiss",
            RobustCsgError::KerfSpanningComponent { .. } => "KerfSpanningComponent",
            RobustCsgError::SeparatorClearanceLost => "SeparatorClearanceLost",
            RobustCsgError::AmbiguousShellWinding { .. } => "AmbiguousShellWinding",
            RobustCsgError::InvalidTransform { .. } => "InvalidTransform",
        }
    }

    #[test]
    fn every_robust_csg_error_variant_renders_an_operator_message() {
        let variants = [
            RobustCsgError::InvalidInput {
                reason: "the mesh has no triangles".to_string(),
            },
            RobustCsgError::Kernel {
                reason: "the native kernel refused the input".to_string(),
            },
            RobustCsgError::UnexpectedComponents { components: 3 },
            RobustCsgError::SeparatorMiss,
            RobustCsgError::KerfSpanningComponent { component: 1 },
            RobustCsgError::SeparatorClearanceLost,
            RobustCsgError::AmbiguousShellWinding {
                shell: 0,
                reason: "the shell is inward".to_string(),
            },
            RobustCsgError::InvalidTransform {
                reason: "the transform is singular".to_string(),
            },
        ];
        for variant in &variants {
            assert!(!variant_name(variant).is_empty());
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occlu-") && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }
}
