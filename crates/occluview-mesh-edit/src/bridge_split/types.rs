use glam::Vec3;

use crate::MeshEditBuffers;

/// Separator-disc placement for one bridge split.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BridgeSplitRequest {
    /// Point on the separation plane, in mesh coordinates; must be finite.
    pub center: Vec3,
    /// Normalized before use; must be finite and longer than about 1.5e-8.
    pub normal: Vec3,
    /// Width of the removed gap in millimeters; must be finite and positive.
    pub kerf_mm: f32,
    /// Requested separator-disc radius in millimeters; must be finite, positive
    /// and at most `max_disc_radius_mm`.
    pub disc_radius_mm: f32,
    /// Largest accepted disc radius in millimeters; must be finite and positive.
    pub max_disc_radius_mm: f32,
}

/// Counts and measurements from one bridge split.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeSplitReport {
    /// Triangles in the source mesh.
    pub input_triangles: usize,
    /// Triangles in part A after capping.
    pub part_a_triangles: usize,
    /// Triangles in part B after capping.
    pub part_b_triangles: usize,
    /// Requested gap between the cut planes, in millimeters.
    pub kerf_mm: f32,
    /// Disc radius used for the cut, in millimeters.
    pub disc_radius_mm: f32,
    /// Smallest disc radius that would span the cut, in millimeters; the robust
    /// CSG fallback reports the selected radius instead.
    pub required_disc_radius_mm: f32,
    /// Cut rims capped on part A.
    pub part_a_cut_loops: usize,
    /// Cut rims capped on part B.
    pub part_b_cut_loops: usize,
    /// True when the split guarantees closed parts; `split_bridge_surface` always reports false.
    pub parts_closed: bool,
}

/// Two closed parts and their split report.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeSplitResult {
    /// Part on the positive side of the separation-plane normal.
    pub part_a: MeshEditBuffers,
    /// Part on the negative side of the separation-plane normal.
    pub part_b: MeshEditBuffers,
    /// Measurements for this split.
    pub report: BridgeSplitReport,
}

/// Two pieces from an open surface; capping is best effort, so closure is not guaranteed.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSplitResult {
    /// Part on the positive side of the separation-plane normal.
    pub part_a: MeshEditBuffers,
    /// Part on the negative side of the separation-plane normal.
    pub part_b: MeshEditBuffers,
    /// Measurements for this split.
    pub report: BridgeSplitReport,
}
