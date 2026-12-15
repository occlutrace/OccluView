//! Finite-cylinder subtraction for closed meshes (feature `robust-csg`).
//!
//! All meshes are indexed triangles in millimeters. `prepare_robust_solid`
//! recovers closed shells, unions overlapping additive shells, subtracts contained
//! voids, and rejects input that is not a closed solid. A split removes a finite
//! separator disc and returns the two logical sides with physical-component and
//! cut-loop counts; `validate_separator_clearance` rejects a closed mesh that
//! enters the tolerance-shrunk disc. Failures are `RobustCsgError`.

use thiserror::Error;

/// An indexed `f64` triangle mesh. Closedness is checked by preparation.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMesh {
    /// Vertex positions in millimeters.
    pub positions: Vec<[f64; 3]>,
    /// Triangle vertex indices, three per triangle.
    pub indices: Vec<u64>,
}

/// A closed triangle mesh in millimeters; one split side may merge several components.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMeshPart {
    /// Vertex positions in millimeters.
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
    /// Geometry on the side the separator disc normal points towards. A component the
    /// disc does not cut joins the side of its projection midpoint, with zero joining part A.
    pub part_a: RobustMeshPart,
    /// Geometry on the side opposite the separator disc normal under the same rule.
    pub part_b: RobustMeshPart,
    /// Component and cut-loop counts for both parts.
    pub report: RobustSplitReport,
}

/// Finite cylindrical separator in world space; positions and lengths are in millimeters.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SeparatorDisc {
    /// Finite disc center in world space, in millimeters.
    pub center: [f64; 3],
    /// Input direction from Part B towards Part A; requires finite components and a finite
    /// length above `f64::EPSILON`; split and clearance operations normalize it.
    pub normal: [f64; 3],
    /// Positive finite removed slab thickness in millimeters, centered on the disc plane.
    pub kerf_mm: f64,
    /// Positive finite disc radius in millimeters.
    pub radius_mm: f64,
}

/// Failure of finite cylindrical-disc subtraction.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum RobustCsgError {
    /// A supplied mesh or separator value, or a derived mesh structure, is unusable.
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
        /// Index of the offending component in kernel decomposition order across all transformed
        /// source solids, before parts are sorted by bounds.
        component: usize,
    },
    /// A tested mesh intersects the tolerance-shrunk separator, or the clearance overlap volume is not finite.
    #[error("result mesh intersects the interior of the separator clearance")]
    SeparatorClearanceLost,
    /// An inward shell is not a proper cavity of the additive solids.
    #[error("inward shell {shell} is not supported by the robust prepared-solid slice: {reason}")]
    AmbiguousShellWinding {
        /// Index of the shell among the prepared shells.
        shell: usize,
        /// Why the shell is unsupported.
        reason: String,
    },
    /// The placement transform has non-finite entries, a zero, non-finite or ill-conditioned
    /// linear part, or maps to non-finite positions.
    #[error("invalid robust CSG placement transform: {reason}")]
    InvalidTransform {
        /// What is wrong with the transform.
        reason: String,
    },
}

fn invalid_input(reason: &str) -> RobustCsgError {
    RobustCsgError::InvalidInput {
        reason: reason.to_string(),
    }
}

fn kernel_error(error: impl std::fmt::Display) -> RobustCsgError {
    RobustCsgError::Kernel {
        reason: error.to_string(),
    }
}

/// Axis-aligned bounds; empty input yields `(+inf, -inf)` in every axis.
fn position_bounds(positions: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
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
mod disjoint_set;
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
    use std::collections::BTreeSet;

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
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occlu-") && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
        let messages = variants
            .iter()
            .map(ToString::to_string)
            .collect::<BTreeSet<_>>();
        assert_eq!(
            messages.len(),
            variants.len(),
            "two variants render the same operator message"
        );
    }
}
