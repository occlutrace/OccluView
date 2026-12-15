//! Search request: both meshes with their frames, optional landmarks and seeds, and the settings.

use std::time::Duration;

use glam::{DAffine3, DVec3};

use occluview_geometry::surface::Soup;

use crate::Rigid;

/// How the two surfaces' normals must agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NormalPolicy {
    #[default]
    Match,
    Opposed,
    Unsigned,
}

/// Group of input scalars that validation names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputField {
    MovingPositions,
    FixedPositions,
    MovingAffine,
    FixedAffine,
    SeedRotation,
    SeedTranslation,
    LandmarkMoving,
    LandmarkFixed,
    LandmarkNormals,
}

/// Why registration input was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentInputError {
    NonFinite {
        field: InputField,
        index: usize,
    },
}

/// How wide a search to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchProfile {
    #[default]
    Standard,
    /// Only the caller's seeds and landmarks; `Verified` requires `Standard`.
    Local,
}

/// Which triangles may match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RegionPolicy {
    #[default]
    AllEligible,
    ReferenceRoi,
}

/// Policies and budget for one search.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchSettings {
    pub normal_policy: NormalPolicy,
    pub profile: SearchProfile,
    /// Returned pose cap, effective range 1 through 5.
    pub top_k: usize,
    pub reference_regions: RegionPolicy,
    /// Wall allowance including validation, capped by `SearchControl`'s limit.
    pub wall_limit: Duration,
}

impl SearchSettings {
    /// Settings for `profile`: default policies, five poses, profile wall allowance.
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
    pub soup: Soup<'a>,
    pub world_from_local: DAffine3,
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
    pub moving: MeshInput<'a>,
    pub fixed: MeshInput<'a>,
    /// Optional operator constraints; an unusable set is reported, not fatal.
    pub landmarks: &'a [PointPair],
    /// Caller seed poses; an empty slice starts at identity.
    pub seeds: &'a [Rigid],
}
