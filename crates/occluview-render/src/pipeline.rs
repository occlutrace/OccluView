//! Mesh render pipeline state: shader modules, render pipelines, bind-group
//! layouts and the per-renderer uniforms used by live and offscreen draws.
//!
//! The mesh, transparent, point-splat, wireframe, ghost and stencil-face
//! pipelines share one four-group layout: 0 camera, 1 mesh uniform, 2 texture
//! and contact field, 3 clip plane. The Sculpt feedback, Sculpt tool and cap
//! pipelines use their own layouts. Each [`Renderer`] owns its camera and
//! Sculpt uniforms; [`Renderer::new_peer`] clones the immutable handles to make
//! a sibling on the same device. Uncaptured wgpu errors are latched;
//! [`Renderer::new_peer`] siblings share the latch and the fault flag.

use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc, Mutex,
};

use occluview_core::{MeshKind, Vertex};

use crate::camera::GpuCamera;
use crate::clipping::ClipPlane;
use crate::gpu::GpuMesh;
use crate::mesh_uniform::GpuMeshUniform;
use crate::sculpt_cursor::{SculptBrushUniform, SculptToolShape, SculptToolUniform};

mod builders;
mod init;
mod layouts;

#[cfg(test)]
mod tests;

pub use init::live_depth_format;

/// Shared latch for the latest wgpu error; the default handler panics.
pub(crate) type GpuErrorLatch = Arc<Mutex<Option<String>>>;

pub(crate) fn record_gpu_error(latch: &GpuErrorLatch, message: String) {
    tracing::error!(gpu_error = %message, "wgpu reported an uncaptured GPU error");
    if let Ok(mut slot) = latch.lock() {
        *slot = Some(message);
    }
}

pub(crate) fn record_gpu_fault(
    latch: &GpuErrorLatch,
    faulted: &AtomicBool,
    message: String,
) {
    faulted.store(true, Ordering::Release);
    record_gpu_error(latch, message);
}

pub(crate) fn drain_gpu_error(latch: &GpuErrorLatch) -> Option<String> {
    latch.lock().ok().and_then(|mut slot| slot.take())
}

/// Bind groups for the Sculpt surface feedback pass: 0 camera, 1 mesh,
/// 2 clip plane, 3 brush uniform.
pub(crate) struct SculptSurfaceFeedbackBindings<'a> {
    pub(crate) camera_bg: &'a wgpu::BindGroup,
    pub(crate) mesh_bg: &'a wgpu::BindGroup,
    pub(crate) clip_bg: &'a wgpu::BindGroup,
    pub(crate) mesh: &'a GpuMesh,
}

const SHADER_SRC: &str = include_str!("../shaders/mesh.wgsl");
const CAP_SHADER_SRC: &str = include_str!("../shaders/cap.wgsl");
const SCULPT_TOOL_SHADER_SRC: &str = include_str!("../shaders/sculpt_tool.wgsl");
/// Vertices of the two triangles that make up each point-splat quad.
const POINT_SPLAT_VERTEX_COUNT: u32 = 6;
/// Point-splat viewport in pixels used until `set_point_splat_viewport` runs.
const DEFAULT_POINT_SPLAT_VIEWPORT: [f32; 2] = [1024.0, 768.0];

/// Cap quad vertex layout: one `Float32x3` position per vertex, 12-byte stride.
fn cap_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: 12,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 0,
            shader_location: 0,
        }],
    }
}

/// Instance layout for one `Vertex`: position at 0, normal at 12, packed
/// RGBA8 color at 24 and uv at 28; stride is `size_of::<Vertex>()`.
fn point_instance_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 12,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint8x4,
                offset: 24,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 28,
                shader_location: 3,
            },
        ],
    }
}

/// Long-lived GPU state for one viewport or offscreen renderer: device, queue,
/// shader pipelines, bind-group layouts and the camera and Sculpt uniforms.
/// Uniform writes go through `&self` and are ordered before later submissions.
pub struct Renderer {
    pub(crate) device: Arc<wgpu::Device>,
    pub(crate) queue: Arc<wgpu::Queue>,
    pub(crate) triangle_pipeline: wgpu::RenderPipeline,
    pub(crate) point_pipeline: wgpu::RenderPipeline,
    pub(crate) transparent_pipeline: wgpu::RenderPipeline,
    pub(crate) transparent_point_pipeline: wgpu::RenderPipeline,
    pub(crate) wireframe_pipeline: wgpu::RenderPipeline,
    pub(crate) ghost_pipeline: wgpu::RenderPipeline,
    pub(crate) sculpt_feedback_pipeline: wgpu::RenderPipeline,
    pub(crate) sculpt_tool_pipeline: wgpu::RenderPipeline,

    pub(crate) camera_layout: wgpu::BindGroupLayout,
    pub(crate) camera_buffer: wgpu::Buffer,
    pub(crate) mesh_layout: wgpu::BindGroupLayout,
    pub(crate) texture_layout: wgpu::BindGroupLayout,
    pub(crate) clip_layout: wgpu::BindGroupLayout,
    /// Sculpt brush uniform layout, shared with peer renderers.
    pub(crate) sculpt_brush_layout: wgpu::BindGroupLayout,
    pub(crate) sculpt_tool_layout: wgpu::BindGroupLayout,

    /// Mutable per-renderer state; peers share only immutable handles.
    sculpt_brush_buffer: wgpu::Buffer,
    sculpt_brush_bind_group: wgpu::BindGroup,
    sculpt_tool_buffer: wgpu::Buffer,
    sculpt_tool_bind_group: wgpu::BindGroup,
    sculpt_tool_shape: AtomicU32,
    sculpt_tool_cone_buffer: wgpu::Buffer,
    sculpt_tool_cone_vertex_bytes: u64,
    sculpt_tool_cone_index_count: u32,
    sculpt_tool_cylinder_buffer: wgpu::Buffer,
    sculpt_tool_cylinder_vertex_bytes: u64,
    sculpt_tool_cylinder_index_count: u32,
    sculpt_tool_knife_buffer: wgpu::Buffer,
    sculpt_tool_knife_vertex_bytes: u64,
    sculpt_tool_knife_index_count: u32,

    point_splat_viewport_width_bits: AtomicU32,
    point_splat_viewport_height_bits: AtomicU32,

    /// Buffer behind `disabled_clip_bind_group`, which applies no clipping.
    pub(crate) disabled_clip_buffer: wgpu::Buffer,
    pub(crate) disabled_clip_bind_group: wgpu::BindGroup,

    pub(crate) depth_format: wgpu::TextureFormat,
    /// Stencil three-pass cap: back faces increment, front faces decrement,
    /// then the cap polygon tests NotEqual(0).
    pub(crate) stencil_back_faces_pipeline: wgpu::RenderPipeline,
    pub(crate) stencil_front_faces_pipeline: wgpu::RenderPipeline,
    pub(crate) cap_pipeline: wgpu::RenderPipeline,
    pub(crate) cap_uniform_layout: wgpu::BindGroupLayout,

    sample_count: u32,
    pub(crate) gpu_error: GpuErrorLatch,
    /// Set by the error handler; cleared by [`Renderer::clear_gpu_fault`].
    pub(crate) gpu_faulted: Arc<AtomicBool>,
}

impl Renderer {
    /// Upload the camera uniform with the point-splat viewport size written into
    /// `pad0` and `pad1`. Call `set_point_splat_viewport` first; this call reads
    /// the size it recorded.
    pub fn set_camera(&self, camera: &GpuCamera) {
        let mut camera = *camera;
        camera.pad0 = f32::from_bits(self.point_splat_viewport_width_bits.load(Ordering::Relaxed));
        camera.pad1 = f32::from_bits(
            self.point_splat_viewport_height_bits
                .load(Ordering::Relaxed),
        );
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera));
    }

    /// Store the point-splat viewport size in pixels; zero becomes one.
    pub fn set_point_splat_viewport(&self, width_px: u32, height_px: u32) {
        let width = (width_px as f32).max(1.0);
        let height = (height_px as f32).max(1.0);
        self.point_splat_viewport_width_bits
            .store(width.to_bits(), Ordering::Relaxed);
        self.point_splat_viewport_height_bits
            .store(height.to_bits(), Ordering::Relaxed);
    }

    /// Create a group-0 bind group over the camera uniform.
    pub fn camera_bind_group(&self) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("occluview camera bind group"),
            layout: &self.camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.camera_buffer.as_entire_binding(),
            }],
        })
    }

    /// Create a buffer sized for one mesh uniform.
    pub(crate) fn mesh_uniform_buffer(&self) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occluview mesh uniform"),
            size: size_of::<GpuMeshUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Create a group-1 bind group over `uniform_buffer`.
    pub(crate) fn mesh_bind_group(&self, uniform_buffer: &wgpu::Buffer) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("occluview mesh bind group"),
            layout: &self.mesh_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        })
    }

    /// Group 2 layout: texture, sampler, contact field; bind groups must supply all three.
    pub(crate) fn texture_bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.texture_layout
    }

    /// Create a buffer sized for one clip plane.
    pub fn clip_uniform_buffer(&self) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occluview clip plane uniform"),
            size: size_of::<ClipPlane>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Create a group-3 bind group over `uniform_buffer`.
    pub fn clip_bind_group(&self, uniform_buffer: &wgpu::Buffer) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("occluview clip bind group"),
            layout: &self.clip_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        })
    }

    /// Upload the sculpt brush uniform.
    pub(crate) fn set_sculpt_brush(&self, brush: &SculptBrushUniform) {
        self.queue
            .write_buffer(&self.sculpt_brush_buffer, 0, bytemuck::bytes_of(brush));
    }

    /// Upload the sculpt tool uniform and record its shape tag.
    pub fn set_sculpt_tool(&self, tool: &SculptToolUniform) {
        self.sculpt_tool_shape.store(tool.shape, Ordering::Relaxed);
        self.queue
            .write_buffer(&self.sculpt_tool_buffer, 0, bytemuck::bytes_of(tool));
    }

    pub(crate) fn sculpt_brush_bind_group(&self) -> &wgpu::BindGroup {
        &self.sculpt_brush_bind_group
    }

    /// Group-3 bind group that applies no clipping.
    pub(crate) fn disabled_clip_bind_group(&self) -> &wgpu::BindGroup {
        &self.disabled_clip_bind_group
    }

    /// Draw one mesh, picking the triangle or point pipeline by `kind`.
    /// Pass `disabled_clip_bind_group()` for no clipping.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        mesh_bg: &wgpu::BindGroup,
        texture_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
        mesh: &GpuMesh,
        kind: MeshKind,
    ) {
        self.draw_inner(
            rpass, camera_bg, mesh_bg, texture_bg, clip_bg, mesh, kind, false,
        );
    }

    /// Issue a transparent draw after opaque geometry has populated depth.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_transparent(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        mesh_bg: &wgpu::BindGroup,
        texture_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
        mesh: &GpuMesh,
        kind: MeshKind,
    ) {
        self.draw_inner(
            rpass, camera_bg, mesh_bg, texture_bg, clip_bg, mesh, kind, true,
        );
    }

    /// Draw only mesh edges through the wireframe pipeline.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_wireframe(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        mesh_bg: &wgpu::BindGroup,
        texture_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
        mesh: &GpuMesh,
    ) {
        rpass.set_pipeline(&self.wireframe_pipeline);
        rpass.set_bind_group(0, camera_bg, &[]);
        rpass.set_bind_group(1, mesh_bg, &[]);
        rpass.set_bind_group(2, texture_bg, &[]);
        rpass.set_bind_group(3, clip_bg, &[]);
        mesh.draw_wireframe(rpass);
    }

    /// Draw the cut-away side of a triangle mesh as a translucent ghost, after
    /// the opaque pass.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_ghost(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        mesh_bg: &wgpu::BindGroup,
        texture_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
        mesh: &GpuMesh,
    ) {
        rpass.set_pipeline(&self.ghost_pipeline);
        rpass.set_bind_group(0, camera_bg, &[]);
        rpass.set_bind_group(1, mesh_bg, &[]);
        rpass.set_bind_group(2, texture_bg, &[]);
        rpass.set_bind_group(3, clip_bg, &[]);
        mesh.draw(rpass, MeshKind::TriangleMesh);
    }

    /// Draw the display-only brush footprint over `bindings.mesh`. Group 2 is the
    /// clip plane and group 3 the brush uniform, not the group 2 texture layout.
    pub(crate) fn draw_sculpt_surface_feedback(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        bindings: SculptSurfaceFeedbackBindings<'_>,
    ) {
        rpass.set_pipeline(&self.sculpt_feedback_pipeline);
        rpass.set_bind_group(0, bindings.camera_bg, &[]);
        rpass.set_bind_group(1, bindings.mesh_bg, &[]);
        rpass.set_bind_group(2, bindings.clip_bg, &[]);
        rpass.set_bind_group(3, self.sculpt_brush_bind_group(), &[]);
        bindings
            .mesh
            .draw(rpass, MeshKind::TriangleMesh);
    }

    /// Draw the translucent Sculpt tool volume; depth-tested, never writes depth.
    pub fn draw_sculpt_tool(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
    ) {
        rpass.set_pipeline(&self.sculpt_tool_pipeline);
        rpass.set_bind_group(0, camera_bg, &[]);
        rpass.set_bind_group(1, &self.sculpt_tool_bind_group, &[]);
        rpass.set_bind_group(2, clip_bg, &[]);
        let (buffer, vertex_bytes, index_count) = match self.sculpt_tool_shape_tag() {
            shape if shape == SculptToolShape::Cylinder as u32 => (
                &self.sculpt_tool_cylinder_buffer,
                self.sculpt_tool_cylinder_vertex_bytes,
                self.sculpt_tool_cylinder_index_count,
            ),
            shape if shape == SculptToolShape::Knife as u32 => (
                &self.sculpt_tool_knife_buffer,
                self.sculpt_tool_knife_vertex_bytes,
                self.sculpt_tool_knife_index_count,
            ),
            _ => (
                &self.sculpt_tool_cone_buffer,
                self.sculpt_tool_cone_vertex_bytes,
                self.sculpt_tool_cone_index_count,
            ),
        };
        if index_count == 0 {
            return;
        }
        rpass.set_vertex_buffer(0, buffer.slice(..vertex_bytes));
        rpass.set_index_buffer(buffer.slice(vertex_bytes..), wgpu::IndexFormat::Uint32);
        rpass.draw_indexed(0..index_count, 0, 0..1);
    }

    fn sculpt_tool_shape_tag(&self) -> u32 {
        self.sculpt_tool_shape.load(Ordering::Relaxed)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_inner(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        camera_bg: &wgpu::BindGroup,
        mesh_bg: &wgpu::BindGroup,
        texture_bg: &wgpu::BindGroup,
        clip_bg: &wgpu::BindGroup,
        mesh: &GpuMesh,
        kind: MeshKind,
        transparent: bool,
    ) {
        let pipe = match (kind, transparent) {
            (MeshKind::TriangleMesh, false) => &self.triangle_pipeline,
            (MeshKind::PointCloud, false) => &self.point_pipeline,
            (MeshKind::TriangleMesh, true) => &self.transparent_pipeline,
            (MeshKind::PointCloud, true) => &self.transparent_point_pipeline,
        };
        rpass.set_pipeline(pipe);
        rpass.set_bind_group(0, camera_bg, &[]);
        rpass.set_bind_group(1, mesh_bg, &[]);
        rpass.set_bind_group(2, texture_bg, &[]);
        rpass.set_bind_group(3, clip_bg, &[]);
        match kind {
            MeshKind::TriangleMesh => mesh.draw(rpass, kind),
            MeshKind::PointCloud => {
                rpass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                rpass.draw(0..POINT_SPLAT_VERTEX_COUNT, 0..mesh.vertex_count);
            }
        }
    }

    /// Maximum 2D texture dimension this device accepts, in texels; may be
    /// below the requested size.
    #[must_use]
    pub fn granted_texture_dimension(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// GPU device used by this renderer.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// GPU queue used by this renderer.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Submit staged queue writes and wait. Returns the device polling error.
    ///
    /// # Errors
    /// Returns the error from polling the waited submission.
    pub fn wait_for_queue_idle(&self) -> Result<(), wgpu::PollError> {
        let submission = self.queue.submit(std::iter::empty());
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .map(|_| ())
    }

    /// Take the latched GPU error message, clearing the latch.
    pub fn take_gpu_error(&self) -> Option<String> {
        drain_gpu_error(&self.gpu_error)
    }

    /// Whether a GPU fault is latched.
    #[must_use]
    pub fn is_gpu_faulted(&self) -> bool {
        self.gpu_faulted.load(Ordering::Acquire)
    }

    /// Re-enable GPU work after an acknowledged fault; the error latch stays.
    pub fn clear_gpu_fault(&self) {
        self.gpu_faulted.store(false, Ordering::Release);
    }

    /// Whether an unread GPU error is latched.
    #[must_use]
    pub fn is_gpu_error_pending(&self) -> bool {
        self.gpu_error.lock().is_ok_and(|slot| slot.is_some())
    }

    /// Depth texture format used by this renderer.
    pub fn depth_format(&self) -> wgpu::TextureFormat {
        self.depth_format
    }

    /// Multisample count used by this renderer.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn sample_count(&self) -> u32 {
        self.sample_count
    }
}

fn multisample_state(sample_count: u32) -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: sample_count.max(1),
        mask: !0,
        alpha_to_coverage_enabled: false,
    }
}
