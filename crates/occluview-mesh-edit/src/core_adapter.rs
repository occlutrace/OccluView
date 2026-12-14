use occluview_core::{CoreError, Mesh, MeshKind, MeshTexture, Vertex};

use crate::{
    component_at_triangle, crop_to_selected_faces, delete_selected_faces, fill_holes,
    fill_selected_holes, invert_orientation, repair_mesh, selected_connected_components,
    EditVertex, FaceSelection, MeshEditBuffers, MeshEditError, MeshEditOptions, MeshEditReport,
    MeshEditResult as KernelEditResult, MeshTopology, RepairOptions, RepairReport,
};

/// A core mesh rebuilt after a face edit, with its report.
#[derive(Clone, Debug)]
pub struct CoreMeshEditResult {
    /// Rebuilt mesh carrying the edit.
    pub mesh: Mesh,
    /// Counts from the kernel edit.
    pub report: MeshEditReport,
}

/// A core mesh rebuilt by the repair pipeline, with its report.
#[derive(Clone, Debug)]
pub struct CoreMeshRepairResult {
    /// Repaired mesh.
    pub mesh: Mesh,
    /// Counts from every repair pass that ran.
    pub report: RepairReport,
}

#[derive(Clone, Copy)]
enum RebuildPolicy {
    Edit,
    PreserveTexture,
    Sculpt,
}

impl RebuildPolicy {
    /// Whether the rebuild keeps the source texture even when every UV is zero.
    fn keeps_texture_without_uvs(self) -> bool {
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

/// Whether any output vertex carries a non-zero UV. `[0.0, 0.0]` is the absent-UV
/// sentinel of the format loaders; without compaction, unreferenced vertices still
/// count toward the texture decision.
fn mesh_has_uvs(buffers: &MeshEditBuffers) -> bool {
    buffers
        .vertices
        .iter()
        .any(|vertex| vertex.uv != [0.0, 0.0])
}

fn source_texture(source: &Mesh) -> Option<MeshTexture> {
    source.texture().cloned()
}

/// Copy a core mesh into editable vertex, index, and topology buffers.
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

/// Rebuild a core mesh from edit buffers, keeping the source name.
///
/// The source texture is kept when any output vertex has a non-zero UV; a
/// non-compacting edit keeps unreferenced vertices, so their UVs still count.
///
/// # Errors
/// Returns `CoreError` when the buffers hold invalid indices or a point cloud carries indices.
pub fn mesh_from_edit_buffers_like(
    source: &Mesh,
    buffers: MeshEditBuffers,
) -> Result<Mesh, CoreError> {
    mesh_from_edit_buffers_with_name(source, buffers, source.name().map(str::to_owned))
}

/// Vertex and index slices of a live sculpt session.
///
/// Implementors return the session's current buffers. The adapter clones them,
/// keeps every authored normal, and mints a fresh `topology_id` for the rebuilt
/// mesh.
pub trait SculptSessionBuffers {
    /// Vertices currently held by the session.
    fn sculpt_vertices(&self) -> &[EditVertex];
    /// Triangle indices currently held by the session.
    fn sculpt_indices(&self) -> &[u32];
}

/// Rebuild a core mesh from a live sculpt session.
///
/// Clones the session buffers, keeps every authored normal, keeps the source name,
/// and mints a fresh `topology_id`. The source texture is kept when any vertex has
/// a non-zero UV.
///
/// # Errors
/// Returns `CoreError` when the session indices do not form a valid triangle mesh.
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

fn mesh_from_edit_buffers_with_name(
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

    if let Some(texture) = texture.filter(|_| policy.keeps_texture_without_uvs() || has_uvs) {
        mesh.set_texture(texture);
    }

    Ok(mesh)
}

/// Delete selected faces from a core mesh.
///
/// # Errors
/// Returns `CoreError` when the selection, mesh, or options fail validation, or the rebuild fails.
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
/// Returns `CoreError` when the selection, mesh, or options fail validation, or the rebuild fails.
pub fn crop_mesh_to_selected_faces(
    source: &Mesh,
    selection: &FaceSelection,
    options: MeshEditOptions,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| {
        crop_to_selected_faces(buffers, selection, options)
    })
}

/// Fill boundary holes in a core mesh that pass the loop and perimeter limits.
///
/// `None` runs the whole-mesh fill, which protects the scan border when
/// `protect_scan_border` is set; `Some` fills only rims the selection holds.
///
/// # Errors
/// Returns `CoreError` when the mesh, selection, or options fail validation, or the rebuild fails.
pub fn fill_holes_in_mesh(
    source: &Mesh,
    selection: Option<&FaceSelection>,
    options: MeshEditOptions,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| fill_holes(buffers, selection, options))
}

/// Close only holes covered by an explicit face selection.
///
/// # Errors
/// Returns `CoreError` when the mesh, selection, or options fail validation, or the rebuild fails.
pub fn fill_selected_holes_in_mesh(
    source: &Mesh,
    selection: &FaceSelection,
    options: MeshEditOptions,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| {
        fill_selected_holes(buffers, selection, options)
    })
}

/// Flip selected triangle winding, or the whole mesh when no selection is given.
///
/// # Errors
/// Returns `CoreError` when the mesh or optional selection fails validation, or the rebuild fails.
pub fn invert_mesh_orientation(
    source: &Mesh,
    selection: Option<&FaceSelection>,
) -> Result<CoreMeshEditResult, CoreError> {
    run_mesh_edit(source, |buffers| invert_orientation(buffers, selection))
}

/// Connected face components within `selection`, with components and members ascending.
///
/// # Errors
/// Returns `CoreError` when the mesh is a point cloud, malformed, or the selection length is wrong.
pub fn selected_connected_components_in_mesh(
    source: &Mesh,
    selection: &FaceSelection,
) -> Result<Vec<Vec<usize>>, CoreError> {
    let buffers = mesh_edit_buffers_from_mesh(source);
    selected_connected_components(&buffers, selection).map_err(mesh_edit_error_to_core)
}

/// Triangle indices of the connected component owning `triangle_index`, ascending.
/// Out-of-range or faceless input gives `Ok(None)`.
///
/// # Errors
/// Returns `CoreError` when the mesh is a point cloud or malformed.
pub fn component_at_triangle_in_mesh(
    source: &Mesh,
    triangle_index: usize,
) -> Result<Option<Vec<usize>>, CoreError> {
    let buffers = mesh_edit_buffers_from_mesh(source);
    component_at_triangle(&buffers, triangle_index).map_err(mesh_edit_error_to_core)
}

/// Run the full mesh-repair pipeline on a core mesh.
///
/// # Errors
/// Returns `CoreError` when repair validation fails or the mesh rebuild fails.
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
