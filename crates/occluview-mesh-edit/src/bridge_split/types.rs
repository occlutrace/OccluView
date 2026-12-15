use glam::Vec3;

use crate::MeshEditBuffers;

/// Separator-disc placement for one bridge split.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BridgeSplitRequest {
    /// Finite point on the separation plane, in mesh coordinates.
    pub center: Vec3,
    /// Normalized before use; finite with squared length above `f64::EPSILON`.
    pub normal: Vec3,
    pub kerf_mm: f32,
    /// Finite, positive, and at most `max_disc_radius_mm`.
    pub disc_radius_mm: f32,
    pub max_disc_radius_mm: f32,
}

/// Counts and measurements from one bridge split.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeSplitReport {
    pub input_triangles: usize,
    pub part_a_triangles: usize,
    pub part_b_triangles: usize,
    pub kerf_mm: f32,
    pub disc_radius_mm: f32,
    /// Radius needed to cover the kerf cross-section plus a clearance margin.
    pub required_disc_radius_mm: f32,
    pub part_a_cut_loops: usize,
    pub part_b_cut_loops: usize,
    /// True when both parts passed closed-manifold validation.
    pub parts_closed: bool,
}

/// Two closed parts and their split report.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeSplitResult {
    pub part_a: MeshEditBuffers,
    pub part_b: MeshEditBuffers,
    pub report: BridgeSplitReport,
}

/// Two pieces from an open surface; capping is best effort, so the parts may remain open.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSplitResult {
    pub part_a: MeshEditBuffers,
    pub part_b: MeshEditBuffers,
    pub report: BridgeSplitReport,
}
