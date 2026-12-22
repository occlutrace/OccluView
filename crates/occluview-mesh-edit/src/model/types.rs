//! Public request, result and payload types for mesh edit operations.

use glam::Mat3;

use crate::MeshEditError;

/// Product-neutral vertex payload; do not weld by position alone.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct EditVertex {
    /// Position in mesh space, in millimeters.
    pub position: [f32; 3],
    /// Shading normal in mesh space; zero when unset.
    pub normal: [f32; 3],
    /// sRGBA, packed 0..=255; white often means no color.
    pub color: [u8; 4],
    /// Texture coordinates.
    pub uv: [f32; 2],
}

impl EditVertex {
    /// Construct a white vertex with zero normal and zero UV.
    #[must_use]
    pub const fn at(position: [f32; 3]) -> Self {
        Self {
            position,
            normal: [0.0; 3],
            color: [255, 255, 255, 255],
            uv: [0.0; 2],
        }
    }
}

/// Connectivity model of an edit payload.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum MeshTopology {
    /// Indexed triangles, three indices per face.
    #[default]
    TriangleMesh,
    /// Face edits reject it.
    PointCloud,
}

/// Vertex and index buffers with the topology they follow.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshEditBuffers {
    /// Vertex payloads.
    pub vertices: Vec<EditVertex>,
    /// Triangle vertex indices, three per triangle.
    pub indices: Vec<u32>,
    /// Connectivity model the indices follow.
    pub topology: MeshTopology,
}

impl MeshEditBuffers {
    /// Triangle count as the index length divided by three.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// Source of attributes for vertices created during an edit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GeneratedVertexPolicy {
    /// Average color and UV from the two boundary endpoints.
    InterpolateBoundary,
}

/// Attribute rules applied when an edit creates geometry.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MeshEditAttributePolicy {
    /// Policy for each generated vertex.
    pub generated_vertex_policy: GeneratedVertexPolicy,
}

impl Default for MeshEditAttributePolicy {
    fn default() -> Self {
        Self {
            generated_vertex_policy: GeneratedVertexPolicy::InterpolateBoundary,
        }
    }
}

/// Options that control a mesh edit and its output.
// No `Eq`: `max_rim_perimeter_mm` is an `f32`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MeshEditOptions {
    /// Drop unreferenced vertices and renumber the output indices.
    pub compact_vertices: bool,
    /// Hard ceiling on boundary loop length, in edges; a selection raises it to
    /// at least `CLOSE_HOLES_EDGE_CEILING`.
    pub max_boundary_loop: usize,
    /// Attribute rules for geometry created by the edit.
    pub attribute_policy: MeshEditAttributePolicy,
    /// Optional rim perimeter cap in millimeters; `None` means no cap.
    pub max_rim_perimeter_mm: Option<f32>,
    /// Linear part of the placement from mesh units to millimeters; rim lengths and the mesh
    /// size they are compared with are measured through it. Identity for a mesh in millimeters.
    pub units_to_mm: Mat3,
    /// Whole-mesh fill only: leave the scan's natural outer boundary open.
    pub protect_scan_border: bool,
    /// Weld triangle soup and drop lone faces before filling.
    pub heal_boundary_rims: bool,
}

impl Default for MeshEditOptions {
    fn default() -> Self {
        Self {
            compact_vertices: false,
            max_boundary_loop: 8192,
            attribute_policy: MeshEditAttributePolicy::default(),
            max_rim_perimeter_mm: None,
            units_to_mm: Mat3::IDENTITY,
            protect_scan_border: true,
            heal_boundary_rims: false,
        }
    }
}

impl MeshEditOptions {
    /// Validate option values.
    ///
    /// # Errors
    /// Returns [`MeshEditError::InvalidOptions`] when `max_boundary_loop` is zero
    /// or `max_rim_perimeter_mm` is not finite and positive.
    pub fn validate(self) -> Result<Self, MeshEditError> {
        if self.max_boundary_loop == 0 {
            return Err(MeshEditError::InvalidOptions {
                reason: "max_boundary_loop must be greater than zero".to_string(),
            });
        }
        if !self.units_to_mm.is_finite() {
            return Err(MeshEditError::InvalidOptions {
                reason: "units_to_mm must be finite".to_string(),
            });
        }
        if let Some(perimeter_mm) = self.max_rim_perimeter_mm
            && (!perimeter_mm.is_finite() || perimeter_mm <= 0.0)
        {
            return Err(MeshEditError::InvalidOptions {
                reason: "max_rim_perimeter_mm must be finite and greater than zero".to_string(),
            });
        }
        Ok(self)
    }
}

/// Per-triangle selection mask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceSelection {
    selected_faces: Vec<bool>,
}

impl FaceSelection {
    /// Wrap a per-triangle mask.
    #[must_use]
    pub fn new(selected_faces: Vec<bool>) -> Self {
        Self { selected_faces }
    }

    /// Borrow the raw mask.
    #[must_use]
    pub fn as_slice(&self) -> &[bool] {
        &self.selected_faces
    }

    /// Number of triangles the mask covers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.selected_faces.len()
    }

    /// Whether the mask has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.selected_faces.is_empty()
    }

    /// Number of entries set to `true`.
    #[must_use]
    pub fn selected_count(&self) -> usize {
        self.selected_faces
            .iter()
            .filter(|selected| **selected)
            .count()
    }

    /// Require one entry per triangle.
    ///
    /// # Errors
    /// Returns [`MeshEditError::InvalidSelectionLength`] when the mask length
    /// differs from `triangle_count`.
    pub fn validate_for_triangle_count(&self, triangle_count: usize) -> Result<(), MeshEditError> {
        let actual = self.len();
        if actual != triangle_count {
            return Err(MeshEditError::InvalidSelectionLength {
                expected: triangle_count,
                actual,
            });
        }
        Ok(())
    }
}

/// Non-fatal issue detected during an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshEditWarning {
    /// A boundary loop was skipped as border, oversize, or damaged.
    DegenerateGeometry,
}

/// Counts and warnings describing one edit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshEditReport {
    /// Vertex count before the edit.
    pub input_vertices: usize,
    /// Triangle count before the edit.
    pub input_triangles: usize,
    /// Vertex count after the edit.
    pub output_vertices: usize,
    /// Triangle count after the edit.
    pub output_triangles: usize,
    /// Input triangles dropped by the edit.
    pub removed_triangles: usize,
    /// Holes closed by the edit.
    pub filled_holes: usize,
    /// Rims left open because they are the scan border.
    pub skipped_border_rims: usize,
    /// Rims left open because they exceed the loop or perimeter cap.
    pub skipped_oversize_rims: usize,
    /// Rims left open because their cap could not be built.
    pub skipped_damaged_rims: usize,
    /// Hole filling: rims a selection touches but does not hold.
    pub skipped_partial_rims: usize,
    /// Healing repairs counted from dropped triangles, welded vertices and removed loose pieces.
    pub healed_rims: usize,
    /// Non-fatal issues raised by the edit.
    pub warnings: Vec<MeshEditWarning>,
}

/// Edited mesh together with its report.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshEditResult {
    /// Output geometry.
    pub mesh: MeshEditBuffers,
    /// Counts and warnings for the run.
    pub report: MeshEditReport,
}
