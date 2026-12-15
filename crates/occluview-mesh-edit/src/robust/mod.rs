//! Finite-cylinder subtraction for closed meshes (feature `robust-csg`).
//! Positions are in millimeters. Preparation recovers closed shells, unions additive shells
//! and subtracts voids; a split removes a finite separator disc and returns both sides.

use thiserror::Error;

/// An indexed `f64` triangle mesh in millimeters; closedness is checked by preparation.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMesh {
    pub positions: Vec<[f64; 3]>,
    pub indices: Vec<u64>,
}

/// A closed triangle mesh in millimeters; one split side may merge several components.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustMeshPart {
    pub positions: Vec<[f64; 3]>,
    pub indices: Vec<u64>,
}

/// Physical component and cut-loop counts for the two parts of a split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RobustSplitReport {
    pub part_a_physical_components: usize,
    pub part_b_physical_components: usize,
    pub part_a_cut_loops: usize,
    pub part_b_cut_loops: usize,
}

/// Two logical parts left after removing a finite cylindrical separator disc.
#[derive(Clone, Debug, PartialEq)]
pub struct RobustSplit {
    /// Side the separator normal points towards; uncut components join by projection midpoint.
    pub part_a: RobustMeshPart,
    pub part_b: RobustMeshPart,
    pub report: RobustSplitReport,
}

/// Finite cylindrical separator in world space; positions and lengths are in millimeters.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SeparatorDisc {
    pub center: [f64; 3],
    /// Direction from Part B to Part A; finite with length above `f64::EPSILON`, normalized internally.
    pub normal: [f64; 3],
    pub kerf_mm: f64,
    pub radius_mm: f64,
}

/// Failure of finite cylindrical-disc subtraction.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum RobustCsgError {
    /// A supplied mesh or separator value, or a derived mesh structure, is unusable.
    #[error("invalid robust CSG input: {reason}")]
    InvalidInput { reason: String },
    /// The native kernel failed or returned malformed geometry.
    #[error("robust CSG kernel failed: {reason}")]
    Kernel { reason: String },
    /// The cut did not produce the required physical components.
    #[error("robust CSG did not yield the required physical components: {components}")]
    UnexpectedComponents {
        /// Number of components the cut produced.
        components: usize,
    },
    /// The disc removes no material, so no cut exists.
    #[error("separator disc misses the prepared solid or only touches it")]
    SeparatorMiss,
    #[error("physical result component {component} spans the separator kerf")]
    KerfSpanningComponent {
        /// Index in kernel decomposition order, before parts are sorted by bounds.
        component: usize,
    },
    #[error("result mesh intersects the interior of the separator clearance")]
    SeparatorClearanceLost,
    #[error("inward shell {shell} is not supported by the robust prepared-solid slice: {reason}")]
    AmbiguousShellWinding {
        /// Index of the shell among the prepared shells.
        shell: usize,
        reason: String,
    },
    /// The placement transform has non-finite entries, an ill-conditioned linear part, or maps to non-finite positions.
    #[error("invalid robust CSG placement transform: {reason}")]
    InvalidTransform { reason: String },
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
