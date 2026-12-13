//! Robust finite-disc CSG fallback: a finite cylinder subtracted from a closed
//! solid, leaving two logical parts. The native Manifold kernel is owned here
//! behind the `robust-csg` feature.

use thiserror::Error;

/// An indexed `f64` triangle mesh.
///
/// Closedness is checked by preparation, not by this type.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMesh {
    /// One position per vertex.
    pub positions: Vec<[f64; 3]>,
    /// Triangle indices into [`Self::positions`].
    pub indices: Vec<u64>,
}

/// One logical output part from a robust separator operation.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMeshPart {
    /// Output positions in the robust kernel's precision.
    pub positions: Vec<[f64; 3]>,
    /// Triangle indices into [`Self::positions`].
    pub indices: Vec<u64>,
}

/// Physical component and cut-loop counts for one robust split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RobustSplitReport {
    /// Disconnected physical solids composed into Part A.
    pub part_a_physical_components: usize,
    /// Disconnected physical solids composed into Part B.
    pub part_b_physical_components: usize,
    /// Separator boundary loops found on Part A, counted as boundary-edge components.
    pub part_a_cut_loops: usize,
    /// Separator boundary loops found on Part B, counted as boundary-edge components.
    pub part_b_cut_loops: usize,
}

/// Two logical parts left after removing a finite cylindrical separator disc.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustSplit {
    /// The part assigned to the positive side of the disc.
    pub part_a: RobustMeshPart,
    /// The part assigned to the negative side of the disc.
    pub part_b: RobustMeshPart,
    /// Physical-component and cut-loop counts of the result.
    pub report: RobustSplitReport,
}

/// Finite separator geometry in world space, in millimetres.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SeparatorDisc {
    /// Centre of the disc's middle plane.
    pub center: [f64; 3],
    /// Direction from Part B towards Part A; normalized by the split operations.
    pub normal: [f64; 3],
    /// Material removed along the normal.
    pub kerf_mm: f64,
    /// Disc radius in the perpendicular plane.
    pub radius_mm: f64,
}

/// Failure from the robust native CSG boundary.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum RobustCsgError {
    /// Invalid input: malformed geometry, a count overflow, or a bad parameter.
    #[error("invalid robust CSG input: {reason}")]
    InvalidInput {
        /// Explanation without geometry payload.
        reason: String,
    },
    /// The native manifold kernel failed or returned malformed output.
    #[error("robust CSG kernel failed: {reason}")]
    Kernel {
        /// Explanation without geometry payload.
        reason: String,
    },
    /// The difference did not leave the required physical components.
    #[error("robust CSG did not yield the required physical components: {components}")]
    UnexpectedComponents {
        /// Number of physical components returned by the difference.
        components: usize,
    },
    /// The disc missed the solid or only touched it.
    #[error("separator disc misses the prepared solid or only touches it")]
    SeparatorMiss,
    /// A physical result component still crosses the kerf slab.
    #[error("physical result component {component} spans the separator kerf")]
    KerfSpanningComponent {
        /// Result-component ordinal.
        component: usize,
    },
    /// A stored result intrudes into the finite separator volume.
    #[error("result mesh intersects the interior of the separator clearance")]
    SeparatorClearanceLost,
    /// An inward or mixed-winding shell was not accepted by the prepared-solid slice.
    #[error("inward shell {shell} is not supported by the robust prepared-solid slice: {reason}")]
    AmbiguousShellWinding {
        /// Shell ordinal in the sorted shell list.
        shell: usize,
        /// Explanation without geometry payload.
        reason: String,
    },
    /// The placement matrix is not finite and invertible.
    #[error("invalid robust CSG placement transform: {reason}")]
    InvalidTransform {
        /// Explanation without geometry payload.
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

    /// Every `RobustCsgError` variant, so the match below stays exhaustive.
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
