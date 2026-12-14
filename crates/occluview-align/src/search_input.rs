//! The search request: both meshes with their authored frames, optional landmarks and seeds, and the settings.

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
        /// Offset within that group.
        index: usize,
    },
}

/// How wide a search to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchProfile {
    /// All seed families with full verification.
    #[default]
    Standard,
    /// Only the caller's seeds and landmarks (identity when no seed is given),
    /// with no look-alike or principal-frame starts; never Verified.
    Local,
}

/// Which triangles may match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RegionPolicy {
    /// Every unmasked triangle.
    #[default]
    AllEligible,
    /// Selects every unmasked triangle, like `AllEligible`; no separate region
    /// input exists.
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
    /// Wall allowance including validation.
    pub wall_limit: Duration,
}

impl SearchSettings {
    /// Settings for `profile` with the default policy, five poses, and its wall allowance.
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

/// A borrowed mesh and its authored local-to-world frame; non-finite scalars
/// are rejected by input validation. Geometry is never mutated.
#[derive(Clone, Copy, Debug)]
pub struct MeshInput<'a> {
    /// Borrowed geometry; never mutated.
    pub soup: Soup<'a>,
    /// Authored local-to-world frame.
    pub world_from_local: DAffine3,
    /// Caller revision counter for this geometry.
    pub revision: u64,
}

/// One landmark correspondence in the two local frames.
#[derive(Clone, Copy, Debug)]
pub struct PointPair {
    /// Moving point in the moving local frame, in mm.
    pub moving_local: DVec3,
    /// Matching fixed point in the fixed local frame, in mm.
    pub fixed_local: DVec3,
    /// Optional outward normals in each local frame, moving then fixed.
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
