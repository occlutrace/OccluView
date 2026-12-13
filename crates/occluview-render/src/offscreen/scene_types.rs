use super::RenderDeadline;
use crate::contact_texture::{ContactFieldTexels, GpuContactMaterial};
use crate::gpu::GpuMesh;
use crate::mesh_uniform::GpuMeshUniform;
use crate::texture::GpuTexture;
use occluview_core::{Mesh, MeshKind, Vertex};
use std::sync::Arc;

/// One entry in a multi-mesh offscreen scene draw: the mesh, its per-mesh
/// uniform, and an optional texture.
pub struct SceneDrawEntry<'a> {
    /// The CPU mesh to upload + draw.
    pub mesh: &'a Mesh,
    /// Per-mesh uniform (model, tint, opacity, `has_texture` flag).
    pub uniform: &'a GpuMeshUniform,
    /// Texture to sample; if `None`, the fallback 1×1 white texture is used.
    pub texture: Option<&'a GpuTexture>,
}

/// CPU-side source for a prepared multi-mesh scene.
pub struct PreparedSceneSource<'a> {
    /// The CPU mesh to upload once into GPU buffers.
    pub mesh: &'a Mesh,
    /// Initial per-mesh uniform.
    pub uniform: GpuMeshUniform,
    /// Whether this layer should draw.
    pub visible: bool,
    /// Whether to draw a technical wireframe overlay for this layer.
    pub wireframe: bool,
    /// The packed contact field this layer paints, when it paints one.
    pub contact: Option<ContactPaintSource>,
}

/// One layer's packed contact field and the revision it was published at.
///
/// Shared behind an `Arc` so [`PreparedSceneUpdate`] has no lifetime. An update
/// whose revision equals the bound one is treated as unchanged.
#[derive(Clone, Debug)]
pub struct ContactPaintSource {
    /// The packed signed field, one `f32` per vertex.
    pub field: Arc<ContactFieldTexels>,
    /// Caller's version token for `field`.
    pub revision: u64,
}

impl ContactPaintSource {
    /// A field at a known revision.
    #[must_use]
    pub fn new(field: Arc<ContactFieldTexels>, revision: u64) -> Self {
        Self { field, revision }
    }

    /// The packed field.
    #[must_use]
    pub fn field(&self) -> &ContactFieldTexels {
        &self.field
    }

    /// The revision token this field was published under.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
}

/// Per-frame material and visibility update for a prepared scene.
#[derive(Clone, Debug)]
pub struct PreparedSceneUpdate {
    /// Topology identity expected for this prepared entry.
    pub topology: PreparedSceneTopology,
    /// Updated per-mesh uniform.
    pub uniform: GpuMeshUniform,
    /// Whether this layer should draw.
    pub visible: bool,
    /// Whether to draw a technical wireframe overlay for this layer.
    pub wireframe: bool,
    /// The contact field this layer paints, or `None` to stop painting one.
    /// Uploaded only when its revision differs from the one already bound.
    pub contact: Option<ContactPaintSource>,
}

/// GPU-uploaded topology identity for one prepared scene entry.
///
/// Captured at upload, not kept live: a sculpt delta that changes the GPU
/// counts makes this token stale, and the next update rebuilds the entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedSceneTopology {
    mesh_topology_id: u64,
    kind: MeshKind,
    vertex_count: usize,
    index_count: usize,
    has_texture: bool,
}

/// One live face row changed by a sculpt remesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SculptFaceUpdate {
    /// Dense triangle slot in the live index prefix.
    pub triangle: u32,
    /// The three vertex ids at that slot.
    pub indices: [u32; 3],
}

/// One existing vertex row changed by a sculpt remesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptVertexUpdate {
    /// Existing vertex id in the live mesh.
    pub vertex: u32,
    /// Updated position, normal and material attributes.
    pub value: Vertex,
}

/// Local geometry changes for one sculpt topology publication.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SculptTopologyDelta {
    /// Vertex count before this publication.
    pub base_vertex_count: usize,
    /// New vertex rows, in append order.
    pub appended_vertices: Vec<Vertex>,
    /// Changed rows below `base_vertex_count`, sorted by vertex id.
    pub updated_vertices: Vec<SculptVertexUpdate>,
    /// Index count before this publication, measured in `u32` elements.
    pub base_index_count: usize,
    /// Current live index prefix length, measured in `u32` elements.
    pub live_index_count: usize,
    /// Changed face rows, sorted by triangle id.
    pub face_updates: Vec<SculptFaceUpdate>,
    /// Face slots whose bounds differ from the cached pick tree.
    pub dirty_triangles: Vec<usize>,
}

/// Work performed while applying one sculpt delta to a prepared GPU entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SculptBufferUpdateStats {
    /// Bytes staged through queue writes.
    pub bytes_written: u64,
    /// Existing GPU bytes copied when a buffer grows.
    pub bytes_copied: u64,
    /// Number of GPU buffers that grew (at most 3: vertex, index, wireframe).
    pub buffers_grown: u8,
    /// Number of changed face rows submitted.
    pub faces_written: u32,
}

impl PreparedSceneTopology {
    /// Build a topology token from the CPU mesh payload.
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

/// A multi-mesh scene uploaded once to GPU memory.
pub struct PreparedScene {
    pub(super) entries: Vec<PreparedSceneEntry>,
}

pub(super) struct PreparedSceneEntry {
    pub(super) mesh: GpuMesh,
    pub(super) uniform_buffer: wgpu::Buffer,
    pub(super) mesh_bind_group: wgpu::BindGroup,
    pub(super) texture: Option<GpuTexture>,
    /// The layer's contact field material, with the revision of the field
    /// currently on the GPU.
    pub(super) contact: Option<EntryContact>,
    pub(super) kind: MeshKind,
    pub(super) topology: PreparedSceneTopology,
    pub(super) opacity: f32,
    pub(super) visible: bool,
    pub(super) wireframe: bool,
}

/// A prepared entry's bound contact field and the revision it was uploaded at.
pub(super) struct EntryContact {
    pub(super) material: GpuContactMaterial,
    pub(super) revision: u64,
}

/// Parameters for an offscreen render.
#[derive(Clone, Copy, Debug)]
pub struct ThumbnailSpec {
    /// Square output dimension in pixels. Must be at least 1.
    pub size_px: u16,
    /// Background color (linear RGBA). Default is transparent.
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
    /// Output dimensions in pixels: `[width, height]`. Both must be at least 1.
    pub size_px: [u16; 2],
    /// Background color (linear RGBA).
    pub background: [f64; 4],
}

/// Inputs for a prepared-scene render with one hard clipping plane.
#[derive(Clone, Copy)]
pub struct PreparedSceneClipRequest<'a> {
    /// GPU scene prepared by this [`Offscreen`] instance.
    pub scene: &'a PreparedScene,
    /// Frame camera.
    pub camera: &'a crate::camera::GpuCamera,
    /// Hard clipping plane for the frame.
    pub clip: &'a crate::clipping::ClipPlane,
    /// Square target size and background.
    pub spec: ThumbnailSpec,
    /// Caller-owned budget for the entire render and readback.
    pub deadline: RenderDeadline,
}

/// Inputs for a prepared scene rendered into an app viewport.
#[derive(Clone, Copy)]
pub struct PreparedViewportRequest<'a> {
    /// GPU scene prepared by this [`Offscreen`] instance.
    pub scene: &'a PreparedScene,
    /// Optional prepared selection overlay.
    pub overlay: Option<&'a PreparedScene>,
    /// Frame camera.
    pub camera: &'a crate::camera::GpuCamera,
    /// Rectangular target size and background.
    pub spec: ViewportSpec,
    /// Caller-owned budget for the entire render and readback.
    pub deadline: RenderDeadline,
}

/// Inputs for a prepared viewport render that also draws the cut-away ghost.
#[derive(Clone, Copy)]
pub struct PreparedViewportClipRequest<'a> {
    /// GPU scene prepared by this [`Offscreen`] instance.
    pub scene: &'a PreparedScene,
    /// Optional prepared selection overlay.
    pub overlay: Option<&'a PreparedScene>,
    /// Frame camera.
    pub camera: &'a crate::camera::GpuCamera,
    /// Clip plane shared with the interactive viewport.
    pub clip: &'a crate::clipping::ClipPlane,
    /// Rectangular target size and background.
    pub spec: ViewportSpec,
    /// Whether the cut-away ghost pass may draw (the operator's preference;
    /// the clip plane itself stays authoritative for when a section exists).
    pub show_ghost: bool,
    /// Caller-owned budget for the entire render and readback.
    pub deadline: RenderDeadline,
}

/// Inputs for rendering one mesh with a hard clipping plane.
#[derive(Clone, Copy)]
pub struct ClippedMeshRequest<'a> {
    /// CPU mesh uploaded for this frame.
    pub mesh: &'a Mesh,
    /// Frame camera.
    pub camera: &'a crate::camera::GpuCamera,
    /// Hard clipping plane for the frame.
    pub clip: &'a crate::clipping::ClipPlane,
    /// Square target size and background.
    pub spec: ThumbnailSpec,
    /// Caller-owned budget for the entire render and readback.
    pub deadline: RenderDeadline,
}

/// Inputs for rendering one mesh with a solid cross-section cut.
#[derive(Clone, Copy)]
pub struct CutMeshRequest<'a> {
    /// CPU mesh uploaded for this frame.
    pub mesh: &'a Mesh,
    /// Frame camera.
    pub camera: &'a crate::camera::GpuCamera,
    /// Cut plane and cap policy.
    pub cut: &'a crate::clipping::CutViewSpec,
    /// Half extent of the generated cap quad in mesh coordinates.
    pub half_extent: f32,
    /// Square target size and background.
    pub spec: ThumbnailSpec,
    /// Caller-owned budget for the entire render and readback.
    pub deadline: RenderDeadline,
}
