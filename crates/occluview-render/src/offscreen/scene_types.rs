use super::RenderDeadline;
use crate::contact_texture::{ContactFieldTexels, GpuContactMaterial};
use crate::gpu::GpuMesh;
use crate::mesh_uniform::GpuMeshUniform;
use crate::pipeline::Renderer;
use crate::texture::GpuTexture;
use occluview_core::{Mesh, MeshKind};
use std::sync::Arc;

/// One mesh, its styling, and an optional texture for a single offscreen draw.
pub struct SceneDrawEntry<'a> {
    /// Mesh data uploaded for this draw.
    pub mesh: &'a Mesh,
    /// Model transform, tint, opacity, and styling for this mesh.
    pub uniform: &'a GpuMeshUniform,
    /// Optional mesh texture, or `None` to use the renderer's fallback texture.
    pub texture: Option<&'a GpuTexture>,
}

/// Mesh and display state used to upload one layer of a prepared scene.
pub struct PreparedSceneSource<'a> {
    /// Mesh data uploaded once for this layer.
    pub mesh: &'a Mesh,
    /// Model transform, tint, opacity, and styling for this layer.
    pub uniform: GpuMeshUniform,
    /// Whether the layer is drawn when the scene renders.
    pub visible: bool,
    /// Whether the layer also draws with wireframe edges.
    pub wireframe: bool,
    /// Contact paint field applied to this layer, if any.
    pub contact: Option<ContactPaintSource>,
}

/// Contact field texels paired with the revision that identifies them.
#[derive(Clone, Debug)]
pub struct ContactPaintSource {
    /// Per-texel contact values to upload as the layer's contact material.
    pub field: Arc<ContactFieldTexels>,
    /// Caller-assigned identity of `field`; any change triggers a material re-upload.
    pub revision: u64,
}

impl ContactPaintSource {
    /// Pair a contact field with its identity revision.
    #[must_use]
    pub fn new(field: Arc<ContactFieldTexels>, revision: u64) -> Self {
        Self { field, revision }
    }

    /// Texels to upload as the contact material.
    #[must_use]
    pub fn field(&self) -> &ContactFieldTexels {
        &self.field
    }

    /// Caller-assigned identity of the wrapped field.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
}

/// Per-frame material and visibility update for a prepared scene.
#[derive(Clone, Debug)]
pub struct PreparedSceneUpdate {
    /// Identity the entry must match; a mismatch makes `PreparedScene::update`
    /// return `false`.
    pub topology: PreparedSceneTopology,
    /// New model transform, tint, opacity, and styling for the layer.
    pub uniform: GpuMeshUniform,
    /// New visibility for the layer.
    pub visible: bool,
    /// New wireframe flag; enabling it requires the entry to hold wireframe indices.
    pub wireframe: bool,
    /// New contact paint field, or `None` to clear it.
    pub contact: Option<ContactPaintSource>,
}

/// Identity of one GPU-resident layer: mesh topology id, mesh kind, vertex
/// and index counts, and texture presence. A sculpt delta that changes a
/// vertex or index count makes it stale; any difference from an entry's
/// identity requires a rebuild.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedSceneTopology {
    mesh_topology_id: u64,
    kind: MeshKind,
    vertex_count: usize,
    index_count: usize,
    has_texture: bool,
}

impl PreparedSceneTopology {
    /// Capture the topology identity of `mesh`.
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

/// GPU buffers and draw state for one prepared layer. `opacity` mirrors the
/// value written to `uniform_buffer` and selects the opaque or blended pass.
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

/// Output size and clear colour for an offscreen thumbnail.
#[derive(Clone, Copy, Debug)]
pub struct ThumbnailSpec {
    /// Square output side length in pixels; must be at least 1.
    pub size_px: u16,
    /// Clear colour as RGBA components in 0.0 to 1.0.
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

/// Output size and clear colour for a viewport render.
#[derive(Clone, Copy, Debug)]
pub struct ViewportSpec {
    /// Output width and height in pixels, in that order; each must be at least 1.
    pub size_px: [u16; 2],
    /// Clear colour as RGBA components in 0.0 to 1.0.
    pub background: [f64; 4],
}

/// Inputs for the display-only Sculpt surface feedback pass.
pub struct SculptSurfaceFeedbackRequest<'a> {
    pub(super) renderer: &'a Renderer,
    pub(super) camera_bg: &'a wgpu::BindGroup,
    pub(super) clip_bg: &'a wgpu::BindGroup,
    pub(super) target_index: usize,
    pub(super) topology: &'a PreparedSceneTopology,
}

impl<'a> SculptSurfaceFeedbackRequest<'a> {
    /// Build a request for the display-only Sculpt surface feedback pass on one prepared entry.
    #[must_use]
    pub fn new(
        renderer: &'a Renderer,
        camera_bg: &'a wgpu::BindGroup,
        clip_bg: &'a wgpu::BindGroup,
        target_index: usize,
        topology: &'a PreparedSceneTopology,
    ) -> Self {
        Self {
            renderer,
            camera_bg,
            clip_bg,
            target_index,
            topology,
        }
    }
}

/// Inputs for a prepared-scene render with one hard clipping plane.
#[derive(Clone, Copy)]
pub struct PreparedSceneClipRequest<'a> {
    /// Scene uploaded to GPU memory to draw.
    pub scene: &'a PreparedScene,
    /// Camera supplying the view and projection.
    pub camera: &'a crate::camera::GpuCamera,
    /// Hard clipping plane applied to the draw.
    pub clip: &'a crate::clipping::ClipPlane,
    /// Output size and clear colour.
    pub spec: ThumbnailSpec,
    /// Time budget for the render.
    pub deadline: RenderDeadline,
}

/// Inputs for a prepared scene rendered into an app viewport.
#[derive(Clone, Copy)]
pub struct PreparedViewportRequest<'a> {
    /// Scene uploaded to GPU memory to draw.
    pub scene: &'a PreparedScene,
    /// Optional second scene drawn over the main scene.
    pub overlay: Option<&'a PreparedScene>,
    /// Camera supplying the view and projection.
    pub camera: &'a crate::camera::GpuCamera,
    /// Output size and clear colour.
    pub spec: ViewportSpec,
    /// Time budget for the render.
    pub deadline: RenderDeadline,
}

/// Inputs for a prepared viewport render that also draws the cut-away ghost.
#[derive(Clone, Copy)]
pub struct PreparedViewportClipRequest<'a> {
    /// Scene uploaded to GPU memory to draw.
    pub scene: &'a PreparedScene,
    /// Optional second scene drawn over the main scene.
    pub overlay: Option<&'a PreparedScene>,
    /// Camera supplying the view and projection.
    pub camera: &'a crate::camera::GpuCamera,
    /// Hard clipping plane applied to the draw.
    pub clip: &'a crate::clipping::ClipPlane,
    /// Output size and clear colour.
    pub spec: ViewportSpec,
    /// Operator preference; the clip plane decides whether a section exists.
    pub show_ghost: bool,
    /// Time budget for the render.
    pub deadline: RenderDeadline,
}

/// Inputs for rendering one mesh with a hard clipping plane.
#[derive(Clone, Copy)]
pub struct ClippedMeshRequest<'a> {
    /// Mesh drawn with the clip applied.
    pub mesh: &'a Mesh,
    /// Camera supplying the view and projection.
    pub camera: &'a crate::camera::GpuCamera,
    /// Hard clipping plane applied to the draw.
    pub clip: &'a crate::clipping::ClipPlane,
    /// Output size and clear colour.
    pub spec: ThumbnailSpec,
    /// Time budget for the render.
    pub deadline: RenderDeadline,
}

/// Inputs for rendering one mesh with a solid cross-section cut.
#[derive(Clone, Copy)]
pub struct CutMeshRequest<'a> {
    /// Mesh drawn with the solid cross-section.
    pub mesh: &'a Mesh,
    /// Camera supplying the view and projection.
    pub camera: &'a crate::camera::GpuCamera,
    /// Cut plane and cap styling.
    pub cut: &'a crate::clipping::CutViewSpec,
    /// Half extent of the generated cap quad, in mesh coordinates.
    pub half_extent: f32,
    /// Output size and clear colour.
    pub spec: ThumbnailSpec,
    /// Time budget for the render.
    pub deadline: RenderDeadline,
}
