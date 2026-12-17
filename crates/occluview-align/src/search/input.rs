//! Search request: both meshes with their frames, optional landmarks and seeds, and the settings.

use std::fmt;
use std::time::Duration;

use glam::{DAffine3, DVec3};

use occluview_geometry::surface::Soup;

use crate::Rigid;

/// How the two surfaces' normals must agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NormalPolicy {
    /// Faces must point the same way.
    #[default]
    Match,
    /// Faces must point opposite ways.
    Opposed,
    /// Either facing is accepted.
    Unsigned,
}

/// Group of input scalars that validation names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputField {
    /// Moving mesh vertex positions in mm.
    MovingPositions,
    /// Fixed mesh vertex positions in mm.
    FixedPositions,
    /// Moving `world_from_local` entries.
    MovingAffine,
    /// Fixed `world_from_local` entries.
    FixedAffine,
    /// Seed quaternion components.
    SeedRotation,
    /// Seed translation in mm.
    SeedTranslation,
    /// Landmark point in the moving local frame.
    LandmarkMoving,
    /// Landmark point in the fixed local frame.
    LandmarkFixed,
    /// Landmark normal components.
    LandmarkNormals,
}

/// Why registration input was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentInputError {
    /// A non-finite scalar was found before searching.
    NonFinite {
        /// Group containing the scalar.
        field: InputField,
        /// Offset within that field's scalar sequence, across all seeds or
        /// landmarks.
        index: usize,
    },
}

impl fmt::Display for AlignmentInputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite { field, index } => {
                write!(formatter, "{field:?} at scalar index {index} is not finite")
            }
        }
    }
}

impl std::error::Error for AlignmentInputError {}

/// How wide a search to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchProfile {
    /// All seed families with full verification.
    #[default]
    Standard,
    /// Only the caller's seeds and landmarks; `Verified` requires `Standard`.
    Local,
}

/// Which triangles may match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RegionPolicy {
    /// Every unmasked triangle.
    #[default]
    AllEligible,
    /// No reference ROI mask is part of the input, so this policy selects every
    /// unmasked triangle like `AllEligible`.
    ReferenceRoi,
}

/// Policies and budget for one search.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchSettings {
    /// How the surfaces' normals must agree.
    pub normal_policy: NormalPolicy,
    /// How wide a search to run.
    pub profile: SearchProfile,
    /// Returned pose cap, effective range 1 through 5.
    pub top_k: usize,
    /// Which triangles may match.
    pub reference_regions: RegionPolicy,
    /// Wall allowance including validation; the effective limit is the smaller
    /// of this and `SearchControl`'s wall limit.
    pub wall_limit: Duration,
}

impl SearchSettings {
    /// Settings for `profile` with the default normal and region policies, five
    /// poses, and the wall allowance of that profile.
    pub fn for_profile(profile: SearchProfile) -> Self {
        Self {
            normal_policy: NormalPolicy::Match,
            profile,
            top_k: 5,
            reference_regions: RegionPolicy::AllEligible,
            wall_limit: Duration::from_secs(match profile {
                SearchProfile::Standard => 10,
                SearchProfile::Local => 5,
            }),
        }
    }
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self::for_profile(SearchProfile::Standard)
    }
}

/// A borrowed mesh and its authored local-to-world frame.
#[derive(Clone, Copy, Debug)]
pub struct MeshInput<'a> {
    /// Borrowed geometry; never mutated.
    pub soup: Soup<'a>,
    /// Authored local-to-world frame.
    pub world_from_local: DAffine3,
    /// Caller revision counter.
    pub revision: u64,
}

/// One landmark correspondence in the two local frames.
#[derive(Clone, Copy, Debug)]
pub struct PointPair {
    /// Moving point in its local frame, mm.
    pub moving_local: DVec3,
    /// Fixed point in its local frame, mm.
    pub fixed_local: DVec3,
    /// Outward normals in each local frame, moving then fixed.
    pub normals_local: Option<[DVec3; 2]>,
}

/// Complete immutable registration input. Empty seed list starts at identity.
#[derive(Clone, Copy, Debug)]
pub struct AlignmentInput<'a> {
    /// Scan to correct.
    pub moving: MeshInput<'a>,
    /// Scan that stays put.
    pub fixed: MeshInput<'a>,
    /// Optional operator constraints; an unusable set is reported, not fatal.
    pub landmarks: &'a [PointPair],
    /// Caller seed poses; an empty slice starts at identity.
    pub seeds: &'a [Rigid],
}
