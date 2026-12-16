//! Geometry loading and search-setting translation for private-acceptance cases.

use std::path::Path;
use std::time::Duration;

use occluview_align::{Confidence, NormalPolicy, RegionPolicy, SearchProfile, SearchSettings};
use occluview_formats::dispatch::read_file_bytes;

use crate::manifest::{NormalPolicySpec, ProfileSpec, RegionSpec, SearchSpec, confidence_rank};
use crate::receipt::sha256;

pub(super) struct LoadedGeometry {
    pub(super) positions: Vec<f32>,
    pub(super) indices: Vec<u32>,
    pub(super) file_sha: [u8; 32],
}

/// Parse an asset, scale its vertices to millimeters, and hash the same bytes.
pub(super) fn load_mesh(path: &Path, scale_to_mm: f64) -> LoadedGeometry {
    let file_bytes =
        read_file_bytes(path).unwrap_or_else(|_| panic!("case asset could not be read"));
    let file_sha = sha256(file_bytes.as_slice());
    let mesh = file_bytes
        .dispatch()
        .unwrap_or_else(|_| panic!("case asset could not be parsed by the product reader"));
    let mut positions = Vec::with_capacity(mesh.vertices().len() * 3);
    for vertex in mesh.vertices() {
        for coordinate in vertex.position {
            let scaled = f64::from(coordinate) * scale_to_mm;
            let coordinate_mm = scaled as f32;
            assert!(
                scaled.is_finite() && coordinate_mm.is_finite(),
                "scaled asset coordinate is not finite"
            );
            positions.push(coordinate_mm);
        }
    }
    LoadedGeometry {
        positions,
        indices: mesh.indices().to_vec(),
        file_sha,
    }
}

pub(super) fn search_settings(spec: &SearchSpec) -> SearchSettings {
    SearchSettings {
        normal_policy: match spec.normal_policy {
            NormalPolicySpec::Match => NormalPolicy::Match,
            NormalPolicySpec::Opposed => NormalPolicy::Opposed,
            NormalPolicySpec::Unsigned => NormalPolicy::Unsigned,
        },
        profile: match spec.profile {
            ProfileSpec::Standard => SearchProfile::Standard,
            ProfileSpec::Local => SearchProfile::Local,
        },
        top_k: spec.top_k,
        reference_regions: match spec.reference_regions {
            RegionSpec::AllEligible => RegionPolicy::AllEligible,
        },
        wall_limit: Duration::from_millis(spec.wall_limit_ms),
    }
}

pub(super) fn confidence_satisfies(actual: Confidence, expected: Confidence) -> bool {
    confidence_rank(actual) >= confidence_rank(expected)
}
