//! Headless render-to-texture for the thumbnail worker, preview pane and app
//! fallback viewport: single-mesh and prepared multi-mesh scenes, optional clip
//! and ghost passes, and a sculpt feedback pass. Output is RGBA8, read back in
//! framebuffer order.

use crate::error::RenderError;
use crate::mesh_uniform::GpuMeshUniform;
use crate::pipeline::Renderer;

mod adapter;
mod deadline;
mod readback;
mod prepared_scene;
mod scene_render;
mod scene_types;
mod single_mesh;
mod targets;

pub use adapter::{AdapterPolicy, AdapterResult};
pub(crate) use adapter::adapter_result_for_device_type;
pub use deadline::RenderDeadline;
pub use prepared_scene::SculptSurfaceFeedbackRequest;
pub use scene_types::{
    ClippedMeshRequest, ContactPaintSource, CutMeshRequest, PreparedScene,
    PreparedSceneClipRequest, PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate,
    PreparedViewportClipRequest, PreparedViewportRequest, SceneDrawEntry, SculptBufferUpdateStats,
    SculptFaceUpdate, SculptTopologyDelta, SculptVertexUpdate, ThumbnailSpec, ViewportSpec,
};

use targets::make_fallback_texture_bind_group;

/// Offscreen renderer. Wraps a headless [`Renderer`].
pub struct Offscreen {
    renderer: Renderer,
    adapter_result: AdapterResult,
    /// Cached group-1 identity bind group (single-mesh path).
    mesh_bind_group: wgpu::BindGroup,
    /// Cached group-2 fallback: white 1x1 base plus the inert contact texel,
    /// used when an entry has no material texture.
    texture_bind_group: wgpu::BindGroup,
}

impl Offscreen {
    /// Refuse new work once the device has faulted, returning the recorded
    /// device error or a fault message.
    fn ensure_gpu_ready(&self) -> Result<(), RenderError> {
        if !self.renderer.is_gpu_faulted() {
            return Ok(());
        }
        let message = self.renderer.take_gpu_error().unwrap_or_else(|| {
            "offscreen GPU renderer is unavailable after a previous device fault".to_owned()
        });
        Err(RenderError::Surface(message))
    }

    /// Create a headless fallback renderer with an `Rgba8Unorm` target.
    ///
    /// # Errors
    /// Returns [`RenderError::NoAdapter`] if no GPU adapter is available.
    #[allow(clippy::unused_async)]
    pub async fn new() -> Result<Self, RenderError> {
        let renderer = Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm).await?;
        Ok(Self::from_renderer(renderer, AdapterResult::Fallback))
    }

    /// Create and verify the preferred adapter without a caller timeout.
    ///
    /// This is the synchronous Preview Pane path: it never turns an unfinished
    /// first frame into a timer-derived result.
    ///
    /// # Errors
    ///
    /// Returns `RenderError::NoAdapter` when neither a verified hardware adapter
    /// nor the fallback adapter can be created.
    pub async fn new_prefer_hardware() -> Result<Self, RenderError> {
        Self::new_with_adapter_policy(
            AdapterPolicy::HardwareThenFallback,
            RenderDeadline::unbounded(),
        )
        .await
    }

    /// Create an offscreen renderer with the caller's adapter policy.
    /// `HardwareThenFallback` probes the hardware adapter and falls back to
    /// software if the probe or the deadline fails.
    ///
    /// # Errors
    /// Returns the fallback error when no adapter can produce a renderer inside
    /// `deadline`.
    pub async fn new_with_adapter_policy(
        policy: AdapterPolicy,
        deadline: RenderDeadline,
    ) -> Result<Self, RenderError> {
        match policy {
            AdapterPolicy::FallbackOnly => {
                Self::new_on_adapter(AdapterResult::Fallback, deadline).await
            }
            AdapterPolicy::HardwareThenFallback => {
                if let Ok(hardware) = Self::new_on_adapter(AdapterResult::Hardware, deadline).await
                {
                    if hardware.can_draw_with_deadline(deadline).await
                        && deadline.remaining().is_ok()
                    {
                        return Ok(hardware);
                    }
                }
                tracing::warn!(
                    "hardware offscreen renderer could not provide a verified frame; using fallback"
                );
                Self::new_on_adapter(AdapterResult::Fallback, deadline).await
            }
        }
    }

    async fn new_on_adapter(
        adapter_result: AdapterResult,
        deadline: RenderDeadline,
    ) -> Result<Self, RenderError> {
        let _ = deadline.remaining()?;
        let renderer =
            Renderer::new_headless_on_adapter(wgpu::TextureFormat::Rgba8Unorm, adapter_result)
                .await?;
        let _ = deadline.remaining()?;
        Ok(Self::from_renderer(renderer, adapter_result))
    }

    fn from_renderer(renderer: Renderer, adapter_result: AdapterResult) -> Self {
        let device = renderer.device();
        let queue = renderer.queue();

        let mesh_uniform_buffer = renderer.mesh_uniform_buffer();
        queue.write_buffer(
            &mesh_uniform_buffer,
            0,
            bytemuck::bytes_of(&GpuMeshUniform::identity()),
        );
        let mesh_bind_group = renderer.mesh_bind_group(&mesh_uniform_buffer);
        let texture_bind_group = make_fallback_texture_bind_group(device, queue, &renderer);

        Self {
            renderer,
            adapter_result,
            mesh_bind_group,
            texture_bind_group,
        }
    }

    /// Draw a known triangle and report whether any of it reached the target.
    /// Demotes an adapter that accepts commands but renders nothing.
    #[must_use]
    pub async fn can_draw_with_deadline(&self, deadline: RenderDeadline) -> bool {
        use glam::Vec3;
        use occluview_core::{MeshBuilder, Vertex};

        let mut builder = MeshBuilder::new();
        let a = builder.push_vertex(Vertex::at(Vec3::new(-0.8, -0.8, 0.0)).with_normal(Vec3::Z));
        let b = builder.push_vertex(Vertex::at(Vec3::new(0.8, -0.8, 0.0)).with_normal(Vec3::Z));
        let c = builder.push_vertex(Vertex::at(Vec3::new(0.0, 0.8, 0.0)).with_normal(Vec3::Z));
        builder.push_triangle(a, b, c);
        let Ok(mesh) = builder.build() else {
            return false;
        };
        let camera = crate::GpuCamera::new(
            glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 3.0), Vec3::ZERO, Vec3::Y),
            glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 3.0),
        );
        let spec = ThumbnailSpec {
            size_px: 16,
            ..ThumbnailSpec::default()
        };
        self.render_with_deadline(&mesh, &camera, spec, deadline)
            .await
            .is_ok_and(|pixels| pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0))
    }

    /// Draw the adapter verification frame without a caller timeout.
    #[must_use]
    pub async fn can_draw(&self) -> bool {
        self.can_draw_with_deadline(RenderDeadline::unbounded())
            .await
    }

    /// Access the underlying renderer (for callers that need device/queue).
    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    /// Return the adapter class that produced this renderer.
    #[must_use]
    pub const fn adapter_result(&self) -> AdapterResult {
        self.adapter_result
    }

    /// Upload a multi-mesh scene once; camera-only redraws reuse its GPU
    /// buffers.
    #[must_use]
    pub fn prepare_scene(&self, sources: &[PreparedSceneSource<'_>]) -> PreparedScene {
        PreparedScene::upload(&self.renderer, sources)
    }

    /// The per-mesh uniform bind group layout (group 1). Exposed so callers
    /// can build per-mesh bind groups for multi-mesh scenes.
    pub fn mesh_bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        self.renderer.mesh_bind_group_layout()
    }
}
