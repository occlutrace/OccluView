use crate::{
    component_at_triangle, crop_to_selected_faces, delete_selected_faces, fill_holes,
    fill_selected_holes, invert_orientation, repair_mesh, selected_connected_components,
    EditVertex, FaceSelection, MeshEditBuffers, MeshEditError, MeshEditOptions, MeshEditReport,
    MeshEditResult as KernelEditResult, MeshTopology, RepairOptions, RepairReport,
};
use occluview_core::{CoreError, Mesh, MeshKind, MeshTexture, Vertex};

/// Result of applying a mesh edit to a core [`Mesh`].
#[derive(Clone, Debug)]
pub struct CoreMeshEditResult {
    /// Edited mesh rebuilt with the source mesh metadata policy.
    pub mesh: Mesh,
    /// Product-neutral operation report.
    pub report: MeshEditReport,
}

/// Result of running the one-click repair pipeline on a core [`Mesh`].
#[derive(Clone, Debug)]
pub struct CoreMeshRepairResult {
    /// Repaired mesh rebuilt with the source mesh metadata policy.
    pub mesh: Mesh,
    /// Per-pass repair report.
    pub report: RepairReport,
}

/// How a rebuild treats the source mesh metadata.
#[derive(Clone, Copy)]
enum RebuildPolicy {
    /// Keep the source name only.
    Edit,
    /// Preserve the source texture even when the buffers carry no UVs.
    PreserveTexture,
    /// Keep the session's authored normals instead of repairing them.
    Sculpt,
}

impl RebuildPolicy {
    fn preserves_source_texture(self) -> bool {
        matches!(self, Self::PreserveTexture)
    }

    fn preserves_sculpt_normals(self) -> bool {
        matches!(self, Self::Sculpt)
    }
}

impl From<&Vertex> for EditVertex {
    fn from(vertex: &Vertex) -> Self {
        Self {
            position: vertex.position,
            normal: vertex.normal,
            color: vertex.color,
            uv: vertex.uv,
        }
    }
}

impl From<&EditVertex> for Vertex {
    fn from(vertex: &EditVertex) -> Self {
        Self {
            position: vertex.position,
            normal: vertex.normal,
            color: vertex.color,
            uv: vertex.uv,
        }
    }
}

fn mesh_has_uvs(buffers: &MeshEditBuffers) -> bool {
    buffers
        .vertices
        .iter()
        .any(|vertex| vertex.uv != [0.0, 0.0])
}

fn source_texture(source: &Mesh) -> Option<MeshTexture> {
    source.texture().cloned()
}

/// Convert a core mesh into product-neutral editable buffers.
#[must_use]
pub fn mesh_edit_buffers_from_mesh(mesh: &Mesh) -> MeshEditBuffers {
    MeshEditBuffers {
        vertices: mesh
            .vertices()
            .iter()
            .map(EditVertex::from)
            .collect(),
        indices: mesh.indices().to_vec(),
        topology: match mesh.kind() {
            MeshKind::TriangleMesh => MeshTopology::TriangleMesh,
            MeshKind::PointCloud => MeshTopology::PointCloud,
        },
    }
}

/// Rebuild a core mesh from editable buffers, using `source` as a template for
/// preserved metadata such as the name and decoded texture.
///
/// # Errors
/// Returns [`CoreError`] if triangle topology buffers contain invalid indices
/// or an invalid index count.
pub fn mesh_from_edit_buffers_like(
    source: &Mesh,
    buffers: MeshEditBuffers,
) -> Result<Mesh, CoreError> {
    mesh_from_edit_buffers_with_name(source, buffers, source.name().map(str::to_owned))
}

/// Live sculpt-session buffers for a whole-layer rebuild. Every sculpt kernel
/// keeps source vertex order and appends new vertices.
pub trait SculptSessionBuffers {
    /// Live vertex attributes, in the session's own vertex order.
    fn sculpt_vertices(&self) -> &[EditVertex];
    /// Live triangle indices into those vertices.
    fn sculpt_indices(&self) -> &[u32];
}

/// Rebuild a core mesh from a live sculpt session after a dab changed topology.
/// A dab can densify the surface under the brush, growing the vertex array and
/// rewriting the triangle list, so [`Mesh::with_sculpted_vertices`] (which
/// freezes `topology_id` because only positions move) does not apply. This mints
/// a fresh `topology_id`, which tells a renderer to drop its exactly-sized GPU
/// buffers and re-upload.
///
/// # Errors
/// Returns [`CoreError`] if the session's buffers are not valid triangle data.
pub fn mesh_from_sculpt_session_like<S: SculptSessionBuffers + ?Sized>(
    source: &Mesh,
    session: &S,
) -> Result<Mesh, CoreError> {
    rebuild_mesh_from_edit_buffers(
        source,
        MeshEditBuffers {
            vertices: session.sculpt_vertices().to_vec(),
            indices: session.sculpt_indices().to_vec(),
            topology: MeshTopology::TriangleMesh,
        },
        source.name().map(str::to_owned),
        RebuildPolicy::Sculpt,
    )
}

pub(crate) fn mesh_from_edit_buffers_with_name(
    source: &Mesh,
    buffers: MeshEditBuffers,
    name: Option<String>,
) -> Result<Mesh, CoreError> {
    rebuild_mesh_from_edit_buffers(source, buffers, name, RebuildPolicy::Edit)
}

pub(crate) fn mesh_from_edit_buffers_named_preserving_texture(
    source: &Mesh,
    buffers: MeshEditBuffers,
    name: Option<String>,
) -> Result<Mesh, CoreError> {
    rebuild_mesh_from_edit_buffers(source, buffers, name, RebuildPolicy::PreserveTexture)
}

fn rebuild_mesh_from_edit_buffers(
    source: &Mesh,
    buffers: MeshEditBuffers,
    name: Option<String>,
    policy: RebuildPolicy,
) -> Result<Mesh, CoreError> {
    let texture = source_texture(source);
    let has_uvs = mesh_has_uvs(&buffers);

    let mut mesh = match buffers.topology {
        MeshTopology::PointCloud => {
            if !buffers.indices.is_empty() {
                return Err(CoreError::Geometry(
                    "point cloud edit buffers must not carry triangle indices".to_string(),
                ));
            }
            let vertices = buffers
                .vertices
                .iter()
                .map(Vertex::from)
                .collect();
            Mesh::point_cloud(name, vertices)
        }
        MeshTopology::TriangleMesh => {
            let vertices = buffers
                .vertices
                .iter()
                .map(Vertex::from)
                .collect();
            if policy.preserves_sculpt_normals() {
                Mesh::new_preserving_sculpt_normals(name, vertices, buffers.indices)?
            } else {
                Mesh::new(name, vertices, buffers.indices)?
            }
        }
    };

    if let Some(texture) = texture.filter(|_| policy.preserves_source_texture() || has_uvs) {
        mesh.set_texture(texture);
    }

    Ok(mesh)
}

/// Delete selected faces from a core mesh.
///
/// # Errors
/// Returns [`CoreError`] for unsupported topology, invalid selection, malformed
/// buffers, or an invalid rebuilt mesh.
pub fn delete_selected_faces_in_mesh(
    source: &Mesh,
    selection: &FaceSelection,
    options: MeshEditOptions,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| {
        delete_selected_faces(buffers, selection, options)
    })
}

/// Keep only selected faces from a core mesh.
///
/// # Errors
/// Returns [`CoreError`] for unsupported topology, invalid selection, malformed
/// buffers, or an invalid rebuilt mesh.
pub fn crop_mesh_to_selected_faces(
    source: &Mesh,
    selection: &FaceSelection,
    options: MeshEditOptions,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| {
        crop_to_selected_faces(buffers, selection, options)
    })
}

/// Fill conservative boundary holes in a core mesh.
///
/// `None` selects every face; use [`fill_selected_holes_in_mesh`] when a selection
/// is mandatory.
///
/// # Errors
/// Returns [`CoreError`] for unsupported topology, malformed buffers, invalid
/// selection, or an invalid rebuilt mesh.
pub fn fill_holes_in_mesh(
    source: &Mesh,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| fill_holes(buffers, selection, options))
}

/// Close only holes covered by an explicit face selection on a core mesh.
/// Unlike [`fill_holes_in_mesh`], this has no whole-mesh fallback.
///
/// # Errors
/// Returns [`CoreError`] for unsupported topology, malformed buffers, invalid
/// selection, or an invalid rebuilt mesh.
pub fn fill_selected_holes_in_mesh(
    source: &Mesh,
    selection: &FaceSelection,
    options: MeshEditOptions,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| {
        fill_selected_holes(buffers, selection, options)
    })
}

/// Flip selected triangle winding, or the whole mesh when no selection is provided.
///
/// # Errors
/// Returns [`CoreError`] for unsupported topology, malformed buffers, invalid
/// selection, or an invalid rebuilt mesh.
pub fn invert_mesh_orientation(
    source: &Mesh,
    selection: Option<&FaceSelection>,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| invert_orientation(buffers, selection))
}

/// Split a selected face mask into connected components on a core mesh.
///
/// Each component is its member triangle indices, ascending. Components are
/// lists rather than full-length masks, so a fragmented selection stays
/// O(selected) in memory instead of O(components × `triangle_count`);
/// materialize one mask at a time.
///
/// # Errors
/// Returns [`CoreError`] for unsupported topology, invalid selection, or
/// malformed mesh data.
pub fn selected_connected_components_in_mesh(
    source: &Mesh,
    selection: &FaceSelection,
) -> Result<Vec<Vec<usize>>, CoreError> {
    let buffers = mesh_edit_buffers_from_mesh(source);
    selected_connected_components(&buffers, selection).map_err(mesh_edit_error_to_core)
}

/// Triangle indices of the connected component that owns `triangle_index` on a
/// core mesh, ascending.
///
/// A soup STL is welded to its true topology first, so the result spans the
/// whole clicked object, not one facet; out-of-range or faceless input gives
/// `Ok(None)`.
///
/// # Errors
/// Returns [`CoreError`] for point-cloud topology or malformed triangle data.
pub fn component_at_triangle_in_mesh(
    source: &Mesh,
    triangle_index: usize,
) -> Result<Option<Vec<usize>>, CoreError> {
    let buffers = mesh_edit_buffers_from_mesh(source);
    component_at_triangle(&buffers, triangle_index).map_err(mesh_edit_error_to_core)
}

/// Run the full mesh-repair pipeline (weld / degenerate / duplicate /
/// non-manifold / orientation / debris / pinhole passes) on a core mesh.
///
/// # Errors
/// Returns [`CoreError`] for unsupported topology, malformed buffers, invalid
/// options, or an invalid rebuilt mesh.
pub fn repair_mesh_in_mesh(
    source: &Mesh,
    options: RepairOptions,
) -> Result<CoreMeshRepairResult, CoreError> {
    let buffers = mesh_edit_buffers_from_mesh(source);
    let result = repair_mesh(&buffers, options).map_err(mesh_edit_error_to_core)?;
    let mesh = mesh_from_edit_buffers_like(source, result.mesh)?;
    Ok(CoreMeshRepairResult {
        mesh,
        report: result.report,
    })
}

fn run_mesh_edit(
    source: &Mesh,
    edit: impl FnOnce(&MeshEditBuffers) -> Result<KernelEditResult, MeshEditError>,
) -> Result<CoreMeshEditResult, CoreError> {
    let buffers = mesh_edit_buffers_from_mesh(source);
    let result = edit(&buffers).map_err(mesh_edit_error_to_core)?;
    let mesh = mesh_from_edit_buffers_like(source, result.mesh)?;
    Ok(CoreMeshEditResult {
        mesh,
        report: result.report,
    })
}

fn mesh_edit_error_to_core(error: MeshEditError) -> CoreError {
    CoreError::Geometry(error.to_string())
}
