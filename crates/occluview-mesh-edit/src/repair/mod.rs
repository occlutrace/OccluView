//! "Repair mesh" pipeline: a fixed pass order over a working copy of the input,
//! from welding through debris removal and tiny-hole fill to compaction.
//!
//! No vertex moves; rims over `tiny_hole_max_edges` stay open; a run that changes
//! nothing returns an exact clone of the input.

use glam::DVec3;

use super::holes::fill_holes_with_outcome;
pub(super) use super::topology_analysis::{
    connected_components, edge_faces, edge_incidence, Components, EdgeIncidence,
};
use super::{
    recompute_all_normals, validate_face_edit_buffers, validate_triangle_mesh_data,
    MeshEditAttributePolicy, MeshEditBuffers, MeshEditError, MeshEditOptions, MeshEditWarning,
};

mod debris;
mod degenerate;
mod manifold;
mod orient;
mod weld;

#[cfg(test)]
mod tests;

/// Options for [`repair_mesh`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct RepairOptions {
    /// Weld quantization step, in mm; capped at `1e-3` of the mesh diagonal.
    pub weld_epsilon: f32,
    pub exact_weld_only: bool,
    /// Largest rim, in edges, that gets filled; larger rims stay open.
    pub tiny_hole_max_edges: usize,
    /// Debris face count as a fraction of the largest component's; `0.0` disables.
    pub debris_face_fraction: f32,
    /// Debris diameter as a fraction of the mesh diagonal; `0.0` disables.
    pub debris_diameter_fraction: f32,
    pub attribute_policy: MeshEditAttributePolicy,
}

impl Default for RepairOptions {
    fn default() -> Self {
        Self {
            weld_epsilon: 1e-4,
            exact_weld_only: false,
            tiny_hole_max_edges: 32,
            debris_face_fraction: 0.02,
            debris_diameter_fraction: 0.10,
            attribute_policy: MeshEditAttributePolicy::default(),
        }
    }
}

impl RepairOptions {
    /// Validate option values before a repair run.
    ///
    /// # Errors
    /// Returns [`MeshEditError::InvalidOptions`] if a value is nonsensical.
    pub fn validate(self) -> Result<Self, MeshEditError> {
        if !self.weld_epsilon.is_finite() || self.weld_epsilon <= 0.0 {
            return Err(MeshEditError::InvalidOptions {
                reason: "weld_epsilon must be finite and greater than zero".to_string(),
            });
        }
        if self.tiny_hole_max_edges == 0 {
            return Err(MeshEditError::InvalidOptions {
                reason: "tiny_hole_max_edges must be greater than zero".to_string(),
            });
        }
        for (name, value) in [
            ("debris_face_fraction", self.debris_face_fraction),
            ("debris_diameter_fraction", self.debris_diameter_fraction),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(MeshEditError::InvalidOptions {
                    reason: format!("{name} must be finite and within 0.0..=1.0"),
                });
            }
        }
        Ok(self)
    }
}

/// Summary of one [`repair_mesh`] run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepairReport {
    pub input_vertices: usize,
    pub input_triangles: usize,
    pub output_vertices: usize,
    pub output_triangles: usize,
    /// Vertices welded onto a representative with the same position, color and UV.
    pub welded_vertices: usize,
    /// Triangles removed for repeated indices or (relatively) zero area.
    pub removed_degenerate_triangles: usize,
    /// Duplicate faces removed (same- and opposite-winding together).
    pub removed_duplicate_triangles: usize,
    pub split_nonmanifold_edges: usize,
    /// Vertices shared by multiple disjoint face fans that were split.
    pub split_bowtie_vertices: usize,
    /// Triangle winding flips; whole-component flips count separately.
    pub reoriented_triangles: usize,
    pub flipped_components: usize,
    pub removed_debris_components: usize,
    pub removed_debris_triangles: usize,
    pub filled_holes: usize,
    pub open_rims_left: usize,
    pub removed_unreferenced_vertices: usize,
    /// Rims that could not be capped (non-simple, degenerate, or blocked).
    pub warnings: Vec<MeshEditWarning>,
}

impl RepairReport {
    /// Whether any pass changed mesh content; informational counters do not count.
    #[must_use]
    pub fn changed_content(&self) -> bool {
        self.welded_vertices > 0
            || self.removed_degenerate_triangles > 0
            || self.removed_duplicate_triangles > 0
            || self.split_nonmanifold_edges > 0
            || self.split_bowtie_vertices > 0
            || self.reoriented_triangles > 0
            || self.flipped_components > 0
            || self.removed_debris_components > 0
            || self.removed_debris_triangles > 0
            || self.filled_holes > 0
            || self.removed_unreferenced_vertices > 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RepairResult {
    pub mesh: MeshEditBuffers,
    pub report: RepairReport,
}

/// Run the full repair pipeline in the module's pass order. If nothing changed,
/// the returned mesh is an exact clone of the input.
///
/// # Errors
/// Validation, unsupported-topology, and index-overflow errors.
pub fn repair_mesh(
    mesh: &MeshEditBuffers,
    options: RepairOptions,
) -> Result<RepairResult, MeshEditError> {
    let options = options.validate()?;
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    super::validate::validate_finite_positions(&mesh.vertices)?;

    let mut report = RepairReport {
        input_vertices: mesh.vertices.len(),
        input_triangles: mesh.triangle_count(),
        ..RepairReport::default()
    };
    let mut work = mesh.clone();

    run_repair_passes(&mut work, &options, &mut report)?;
    run_fill_pass(&mut work, &options, &mut report)?;
    compact_unreferenced_vertices(&mut work, &mut report)?;

    if !report.changed_content() {
        report.output_vertices = report.input_vertices;
        report.output_triangles = report.input_triangles;
        return Ok(RepairResult {
            mesh: mesh.clone(),
            report,
        });
    }

    validate_triangle_mesh_data(&work.vertices, &work.indices)?;
    recompute_all_normals(&mut work.vertices, &work.indices)?;
    report.output_vertices = work.vertices.len();
    report.output_triangles = work.triangle_count();
    Ok(RepairResult { mesh: work, report })
}

/// Passes 1–7, sharing one connected-components computation.
fn run_repair_passes(
    work: &mut MeshEditBuffers,
    options: &RepairOptions,
    report: &mut RepairReport,
) -> Result<(), MeshEditError> {
    weld::merge_vertices(work, options.weld_epsilon, options.exact_weld_only, report)?;
    degenerate::remove_triangles(work, report);
    degenerate::remove_duplicates(work, report);
    manifold::split_edges(work, report)?;
    manifold::split_bowties(work, report)?;

    let incidence = edge_incidence(&work.indices);
    let components = connected_components(&work.indices, &incidence);
    orient::run(work, &components, &incidence, report);
    debris::remove_small_components(work, &components, options, report);
    Ok(())
}

/// Pass 8: close tiny rims through the shared hole machinery.
fn run_fill_pass(
    work: &mut MeshEditBuffers,
    options: &RepairOptions,
    report: &mut RepairReport,
) -> Result<(), MeshEditError> {
    let fill_options = MeshEditOptions {
        compact_vertices: false,
        max_boundary_loop: options.tiny_hole_max_edges,
        attribute_policy: options.attribute_policy,
        // Edge count only: never a perimeter cap, never the scan-border guard.
        max_rim_perimeter_mm: None,
        protect_scan_border: false,
        // Conservative walk: the earlier passes already cleaned the rim.
        heal_boundary_rims: false,
    };
    let (result, stats) = fill_holes_with_outcome(work, None, fill_options)?;
    *work = result.mesh;
    report.filled_holes += stats.filled;
    report.open_rims_left += stats.skipped_oversize + stats.skipped_border;
    for _ in 0..stats.skipped_degenerate {
        report.warnings.push(MeshEditWarning::DegenerateGeometry);
    }
    Ok(())
}

/// Pass 9: drop vertices no triangle references; survivors keep their order.
fn compact_unreferenced_vertices(
    work: &mut MeshEditBuffers,
    report: &mut RepairReport,
) -> Result<(), MeshEditError> {
    let mut referenced = vec![false; work.vertices.len()];
    for &index in &work.indices {
        referenced[index as usize] = true;
    }
    let survivors: Vec<usize> = referenced
        .iter()
        .enumerate()
        .filter_map(|(index, &kept)| kept.then_some(index))
        .collect();
    if survivors.len() == work.vertices.len() {
        return Ok(());
    }

    let removed = work.vertices.len() - survivors.len();
    let (vertices, remap) = super::copy_surviving_vertices(&work.vertices, &survivors)?;
    work.indices = super::remap_triangle_indices(&work.indices, &remap)?;
    work.vertices = vertices;
    report.removed_unreferenced_vertices += removed;
    Ok(())
}

fn position_f64(mesh: &MeshEditBuffers, index: u32) -> DVec3 {
    let position = mesh.vertices[index as usize].position;
    DVec3::new(
        f64::from(position[0]),
        f64::from(position[1]),
        f64::from(position[2]),
    )
}

/// Triangle area in `f64` (0 for non-finite input).
pub(super) fn triangle_area_f64(mesh: &MeshEditBuffers, triangle: usize) -> f64 {
    let base = triangle * 3;
    let a = position_f64(mesh, mesh.indices[base]);
    let b = position_f64(mesh, mesh.indices[base + 1]);
    let c = position_f64(mesh, mesh.indices[base + 2]);
    let doubled = (b - a).cross(c - a).length();
    if doubled.is_finite() {
        doubled * 0.5
    } else {
        0.0
    }
}
