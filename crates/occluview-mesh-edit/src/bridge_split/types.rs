use crate::MeshEditBuffers;
use glam::Vec3;

/// Separator-disc placement for one bridge split; part A is the positive side
/// of the kerf slab, part B the negative.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BridgeSplitRequest {
    pub center: Vec3,
    /// Normalized before use; must be finite and not near-zero.
    pub normal: Vec3,
    pub kerf_mm: f32,
    pub disc_radius_mm: f32,
    pub max_disc_radius_mm: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeSplitReport {
    pub input_triangles: usize,
    pub part_a_triangles: usize,
    pub part_b_triangles: usize,
    pub kerf_mm: f32,
    pub disc_radius_mm: f32,
    pub required_disc_radius_mm: f32,
    pub part_a_cut_loops: usize,
    pub part_b_cut_loops: usize,
    pub parts_closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BridgeSplitResult {
    pub part_a: MeshEditBuffers,
    pub part_b: MeshEditBuffers,
    pub report: BridgeSplitReport,
}

/// Two pieces from an open surface; borders are kept, so `report.parts_closed`
/// is false.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSplitResult {
    pub part_a: MeshEditBuffers,
    pub part_b: MeshEditBuffers,
    pub report: BridgeSplitReport,
}
