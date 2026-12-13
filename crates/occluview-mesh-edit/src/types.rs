use super::MeshEditError;

/// A product-neutral vertex payload used by mesh-edit kernels. Kernels must not
/// weld by position alone: formats duplicate a position with different payloads.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct EditVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// sRGBA, packed 0..=255; white often means no color.
    pub color: [u8; 4],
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

/// Whether the input carries triangle connectivity or just points.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum MeshTopology {
    #[default]
    TriangleMesh,
    /// Face edits reject it.
    PointCloud,
}

/// Product-neutral editable mesh buffers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshEditBuffers {
    pub vertices: Vec<EditVertex>,
    /// Triangle indices into `vertices`.
    pub indices: Vec<u32>,
    pub topology: MeshTopology,
}

impl MeshEditBuffers {
    /// Number of triangles represented by `indices`.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GeneratedVertexPolicy {
    InterpolateBoundary,
}

/// Attribute policy shared by mesh edit kernels.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MeshEditAttributePolicy {
    pub generated_vertex_policy: GeneratedVertexPolicy,
}

impl Default for MeshEditAttributePolicy {
    fn default() -> Self {
        Self {
            generated_vertex_policy: GeneratedVertexPolicy::InterpolateBoundary,
        }
    }
}

/// Options shared by mesh edit kernels.
// No `Eq`: `max_rim_perimeter_mm` is an `f32`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MeshEditOptions {
    pub compact_vertices: bool,
    /// Hard ceiling on boundary loop length, in edges. A selection raises it
    /// to at least `CLOSE_HOLES_EDGE_CEILING`. Defaults to 8192.
    pub max_boundary_loop: usize,
    pub attribute_policy: MeshEditAttributePolicy,
    /// Optional cap on a rim's perimeter, in millimetres. `None` means no cap;
    /// applies to whole-mesh and selected filling both.
    pub max_rim_perimeter_mm: Option<f32>,
    /// Whole-mesh fill only: leave the scan's natural outer boundary open.
    pub protect_scan_border: bool,
    /// Hole filling only: heal the cut line before the boundary walk.
    pub heal_boundary_rims: bool,
}

impl Default for MeshEditOptions {
    fn default() -> Self {
        Self {
            compact_vertices: false,
            max_boundary_loop: 8192,
            attribute_policy: MeshEditAttributePolicy::default(),
            max_rim_perimeter_mm: None,
            protect_scan_border: true,
            heal_boundary_rims: false,
        }
    }
}

impl MeshEditOptions {
    /// Validate option values before an edit operation.
    ///
    /// # Errors
    /// Returns [`MeshEditError::InvalidOptions`] if a value is nonsensical.
    pub fn validate(self) -> Result<Self, MeshEditError> {
        if self.max_boundary_loop == 0 {
            return Err(MeshEditError::InvalidOptions {
                reason: "max_boundary_loop must be greater than zero".to_string(),
            });
        }
        if let Some(perimeter_mm) = self.max_rim_perimeter_mm {
            if !perimeter_mm.is_finite() || perimeter_mm <= 0.0 {
                return Err(MeshEditError::InvalidOptions {
                    reason: "max_rim_perimeter_mm must be finite and greater than zero".to_string(),
                });
            }
        }
        Ok(self)
    }
}

/// A face-selection mask, stored in triangle order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceSelection {
    selected_faces: Vec<bool>,
}

impl FaceSelection {
    /// Construct a selection without validating its length.
    #[must_use]
    pub fn new(selected_faces: Vec<bool>) -> Self {
        Self { selected_faces }
    }

    #[must_use]
    pub fn as_slice(&self) -> &[bool] {
        &self.selected_faces
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.selected_faces.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.selected_faces.is_empty()
    }

    /// Number of selected faces.
    #[must_use]
    pub fn selected_count(&self) -> usize {
        self.selected_faces
            .iter()
            .filter(|selected| **selected)
            .count()
    }

    /// Validate the mask length against a triangle count.
    ///
    /// # Errors
    /// Returns [`MeshEditError::InvalidSelectionLength`] on mismatch.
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

/// Non-fatal notes produced by edit kernels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshEditWarning {
    DegenerateGeometry,
}

/// Summary information for a mesh edit operation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshEditReport {
    pub input_vertices: usize,
    pub input_triangles: usize,
    pub output_vertices: usize,
    pub output_triangles: usize,
    pub removed_triangles: usize,
    pub filled_holes: usize,
    /// Hole filling: rims left open as the mesh's natural border.
    pub skipped_border_rims: usize,
    /// Hole filling: rims left open by the edge ceiling or perimeter cap.
    pub skipped_oversize_rims: usize,
    pub skipped_damaged_rims: usize,
    /// Hole filling: rims a selection touches but does not hold. Zero without a
    /// selection.
    pub skipped_partial_rims: usize,
    /// Hole filling: cut-line defects healed before capping.
    pub healed_rims: usize,
    pub warnings: Vec<MeshEditWarning>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshEditResult {
    pub mesh: MeshEditBuffers,
    pub report: MeshEditReport,
}
