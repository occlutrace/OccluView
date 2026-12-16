//! Headless render-to-texture for the thumbnail worker, preview pane and app fallback.
//! Pixels come back RGBA8, top row first, without padding; `_with_deadline` bounds
//! the render and readback.

use glam::Vec3;
use occluview_core::{MeshBuilder, Vertex};

use crate::camera::GpuCamera;
use crate::contact_texture::inert_field_texture;
use crate::error::RenderError;
use crate::mesh_uniform::GpuMeshUniform;
use crate::pipeline::Renderer;
use crate::texture::white_base;

mod adapter;
mod deadline;
mod prepared_scene;
mod readback;
mod scene_render;
mod scene_types;
mod single_mesh;
mod targets;

pub(crate) use adapter::adapter_result_for_device_type;
pub use adapter::{AdapterPolicy, AdapterResult};
pub use deadline::RenderDeadline;
pub use prepared_scene::PreparedScene;
pub use scene_types::{
    ClippedMeshRequest, ContactPaintSource, CutMeshRequest, PreparedSceneClipRequest,
    PreparedSceneDrawRequest, PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate,
    PreparedViewportClipRequest, PreparedViewportRequest, SceneDrawEntry,
    SculptSurfaceFeedbackRequest, ThumbnailSpec, ViewportSpec,
};

/// Render-to-texture context with cached bind groups.
pub struct Offscreen {
    renderer: Renderer,
    adapter_result: AdapterResult,
    mesh_bind_group: wgpu::BindGroup,
    /// Cached group-2 fallback: white 1x1 base, sampler, inert contact-field texel.
    texture_bind_group: wgpu::BindGroup,
}

impl Offscreen {
    fn ensure_gpu_ready(&self) -> Result<(), RenderError> {
        if !self.renderer.is_gpu_faulted() {
            return Ok(());
        }
        let message = self.renderer.take_gpu_error().unwrap_or_else(|| {
            "offscreen GPU renderer is unavailable after a previous device fault".to_owned()
        });
        Err(RenderError::Surface(message))
    }

    /// Create a headless renderer on the forced fallback adapter.
    ///
    /// # Errors
    /// [`RenderError::NoAdapter`] without a fallback adapter,
    /// [`RenderError::Surface`] if setup fails.
    pub async fn new() -> Result<Self, RenderError> {
        let renderer = Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm).await?;
        Ok(Self::from_renderer(renderer, AdapterResult::Fallback))
    }

    /// Create a renderer that probes hardware first and falls back when it cannot draw.
    ///
    /// # Errors
    /// When neither the hardware nor the fallback adapter can be initialized.
    pub async fn new_prefer_hardware() -> Result<Self, RenderError> {
        Self::new_with_adapter_policy(
            AdapterPolicy::HardwareThenFallback,
            RenderDeadline::unbounded(),
        )
        .await
    }

    /// Create a renderer under the caller's adapter policy.
    ///
    /// # Errors
    /// When the deadline has passed or no adapter satisfying `policy` can be initialized.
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
                    && hardware.can_draw_with_deadline(deadline).await
                    && deadline.remaining().is_ok()
                {
                    return Ok(hardware);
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
        // Fail on an expired deadline, the remaining duration is unused.
        let _ = deadline.remaining()?;
        let renderer =
            Renderer::new_headless_on_adapter(wgpu::TextureFormat::Rgba8Unorm, adapter_result)
                .await?;
        // Fail on an expired deadline, the remaining duration is unused.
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
        let texture_bind_group =
            make_fallback_texture_bind_group(device, queue, renderer.texture_bind_group_layout());

        Self {
            renderer,
            adapter_result,
            mesh_bind_group,
            texture_bind_group,
        }
    }

    /// Render a 16x16 probe triangle; `false` when the render fails or no pixel is opaque.
    #[must_use]
    pub async fn can_draw_with_deadline(&self, deadline: RenderDeadline) -> bool {
        let mut builder = MeshBuilder::new();
        let a = builder.push_vertex(Vertex::at(Vec3::new(-0.8, -0.8, 0.0)).with_normal(Vec3::Z));
        let b = builder.push_vertex(Vertex::at(Vec3::new(0.8, -0.8, 0.0)).with_normal(Vec3::Z));
        let c = builder.push_vertex(Vertex::at(Vec3::new(0.0, 0.8, 0.0)).with_normal(Vec3::Z));
        builder.push_triangle(a, b, c);
        let Ok(mesh) = builder.build() else {
            return false;
        };
        let camera = GpuCamera::new(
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

    /// Render the probe triangle with an unbounded deadline.
    #[must_use]
    pub async fn can_draw(&self) -> bool {
        self.can_draw_with_deadline(RenderDeadline::unbounded())
            .await
    }

    /// Borrow the renderer for direct uploads and device queries.
    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    /// Adapter this renderer was created with.
    #[must_use]
    pub const fn adapter_result(&self) -> AdapterResult {
        self.adapter_result
    }

    /// Upload sources into GPU memory for repeated draws.
    #[must_use]
    pub fn prepare_scene(&self, sources: &[PreparedSceneSource<'_>]) -> PreparedScene {
        PreparedScene::prepare(&self.renderer, sources)
    }
}

/// Fallback group-2 bind group; the layout requires all three bindings.
fn make_fallback_texture_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::BindGroup {
    // The views keep their textures alive.
    let (_base_texture, tex_view, sampler) = white_base(device, queue);
    let (_field_texture, field_view) = inert_field_texture(device, queue);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("occluview fallback texture bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&field_view),
            },
        ],
    })
}
