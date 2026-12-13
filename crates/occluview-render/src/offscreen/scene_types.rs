use super::RenderDeadline;
use crate::contact_texture::{ContactFieldTexels, GpuContactMaterial};
use crate::gpu::GpuMesh;
use crate::mesh_uniform::GpuMeshUniform;
use crate::texture::GpuTexture;
use occluview_core::{Mesh, MeshKind, Vertex};
use std::sync::Arc;

/// One mesh draw in a multi-mesh offscreen scene.
pub struct SceneDrawEntry<'a> {
    pub mesh: &'a Mesh,
    /// Model matrix, tint, opacity and the `has_texture` flag.
    pub uniform: &'a GpuMeshUniform,
    /// `None` samples the fallback white texture.
    pub texture: Option<&'a GpuTexture>,
}

/// CPU-side source for a prepared multi-mesh scene.
pub struct PreparedSceneSource<'a> {
    pub mesh: &'a Mesh,
    pub uniform: GpuMeshUniform,
    pub visible: bool,
    pub wireframe: bool,
    pub contact: Option<ContactPaintSource>,
}

/// One layer's packed contact field and its publish revision.
#[derive(Clone, Debug)]
pub struct ContactPaintSource {
    /// Signed field, one `f32` per vertex.
    pub field: Arc<ContactFieldTexels>,
    pub revision: u64,
}

impl ContactPaintSource {
    #[must_use]
    pub fn new(field: Arc<ContactFieldTexels>, revision: u64) -> Self {
        Self { field, revision }
    }

    #[must_use]
    pub fn field(&self) -> &ContactFieldTexels {
        &self.field
    }

    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
}

/// Per-frame material and visibility update for a prepared scene.
#[derive(Clone, Debug)]
pub struct PreparedSceneUpdate {
    pub topology: PreparedSceneTopology,
    pub uniform: GpuMeshUniform,
    pub visible: bool,
    pub wireframe: bool,
    /// Painted field; uploaded when its revision changes.
    pub contact: Option<ContactPaintSource>,
}

/// GPU-uploaded topology identity for one prepared entry.
/// A sculpt delta that changes counts makes it stale; the next update rebuilds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedSceneTopology {
    mesh_topology_id: u64,
    kind: MeshKind,
    vertex_count: usize,
    index_count: usize,
    has_texture: bool,
}

/// One face row changed by a sculpt remesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SculptFaceUpdate {
    /// Dense triangle slot in the live index prefix.
    pub triangle: u32,
    pub indices: [u32; 3],
}

/// One vertex row changed by a sculpt remesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptVertexUpdate {
    pub vertex: u32,
    /// Position, normal and material attributes.
    pub value: Vertex,
}

/// Local geometry changes for one sculpt topology publication.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SculptTopologyDelta {
    pub base_vertex_count: usize,
    /// New rows, in append order.
    pub appended_vertices: Vec<Vertex>,
    /// Changed rows below `base_vertex_count`, sorted by vertex id.
    pub updated_vertices: Vec<SculptVertexUpdate>,
    pub base_index_count: usize,
    /// Live index prefix length, in `u32` elements.
    pub live_index_count: usize,
    /// Changed faces, sorted by triangle id.
    pub face_updates: Vec<SculptFaceUpdate>,
    /// Faces whose bounds differ from the cached pick tree.
    pub dirty_triangles: Vec<usize>,
}

/// Work done applying one sculpt delta to a prepared entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SculptBufferUpdateStats {
    /// Bytes staged through queue writes.
    pub bytes_written: u64,
    /// Bytes copied when a buffer grows.
    pub bytes_copied: u64,
    /// Buffers that grew (vertex, index, wireframe).
    pub buffers_grown: u8,
    pub faces_written: u32,
}

impl PreparedSceneTopology {
    /// Build a topology token from a mesh.
    #[must_use]
    pub fn from_mesh(mesh: &Mesh) -> Self {
        Self {
            mesh_topology_id: mesh.topology_id(),
            kind: mesh.kind(),
            vertex_count: mesh.vertices().len(),
            index_count: mesh.indices().len(),
            has_texture: mesh.texture().is_some(),
        }
    }
}

/// Multi-mesh scene uploaded once to GPU memory.
pub struct PreparedScene {
    pub(super) entries: Vec<PreparedSceneEntry>,
}

pub(super) struct PreparedSceneEntry {
    pub(super) mesh: GpuMesh,
    pub(super) uniform_buffer: wgpu::Buffer,
    pub(super) mesh_bind_group: wgpu::BindGroup,
    pub(super) texture: Option<GpuTexture>,
    pub(super) contact: Option<EntryContact>,
    pub(super) kind: MeshKind,
    pub(super) topology: PreparedSceneTopology,
    pub(super) opacity: f32,
    pub(super) visible: bool,
    pub(super) wireframe: bool,
}

pub(super) struct EntryContact {
    pub(super) material: GpuContactMaterial,
    pub(super) revision: u64,
}

/// Parameters for a square offscreen render.
#[derive(Clone, Copy, Debug)]
pub struct ThumbnailSpec {
    /// Output dimension in pixels; at least 1.
    pub size_px: u16,
    pub background: [f64; 4],
}

impl Default for ThumbnailSpec {
    fn default() -> Self {
        Self {
            size_px: 256,
            background: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

/// Parameters for an interactive rectangular viewport render.
#[derive(Clone, Copy, Debug)]
pub struct ViewportSpec {
    /// `[width, height]` in pixels; both at least 1.
    pub size_px: [u16; 2],
    pub background: [f64; 4],
}

/// Inputs for a prepared-scene render with one hard clipping plane.
#[derive(Clone, Copy)]
pub struct PreparedSceneClipRequest<'a> {
    pub scene: &'a PreparedScene,
    pub camera: &'a crate::camera::GpuCamera,
    pub clip: &'a crate::clipping::ClipPlane,
    pub spec: ThumbnailSpec,
    pub deadline: RenderDeadline,
}

/// Inputs for a prepared scene rendered into an app viewport.
#[derive(Clone, Copy)]
pub struct PreparedViewportRequest<'a> {
    pub scene: &'a PreparedScene,
    pub overlay: Option<&'a PreparedScene>,
    pub camera: &'a crate::camera::GpuCamera,
    pub spec: ViewportSpec,
    pub deadline: RenderDeadline,
}

/// Inputs for a prepared viewport render that also draws the cut-away ghost.
#[derive(Clone, Copy)]
pub struct PreparedViewportClipRequest<'a> {
    pub scene: &'a PreparedScene,
    pub overlay: Option<&'a PreparedScene>,
    pub camera: &'a crate::camera::GpuCamera,
    pub clip: &'a crate::clipping::ClipPlane,
    pub spec: ViewportSpec,
    /// Operator preference; the clip plane decides whether a section exists.
    pub show_ghost: bool,
    pub deadline: RenderDeadline,
}

/// Inputs for rendering one mesh with a hard clipping plane.
#[derive(Clone, Copy)]
pub struct ClippedMeshRequest<'a> {
    pub mesh: &'a Mesh,
    pub camera: &'a crate::camera::GpuCamera,
    pub clip: &'a crate::clipping::ClipPlane,
    pub spec: ThumbnailSpec,
    pub deadline: RenderDeadline,
}

/// Inputs for rendering one mesh with a solid cross-section cut.
#[derive(Clone, Copy)]
pub struct CutMeshRequest<'a> {
    pub mesh: &'a Mesh,
    pub camera: &'a crate::camera::GpuCamera,
    pub cut: &'a crate::clipping::CutViewSpec,
    /// Half extent of the generated cap quad, in mesh coordinates.
    pub half_extent: f32,
    pub spec: ThumbnailSpec,
    pub deadline: RenderDeadline,
}
