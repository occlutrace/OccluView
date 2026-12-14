//! Headless render-to-texture for the thumbnail worker, preview pane and app
//! fallback viewport.
//!
//! `Offscreen` owns a `Renderer` and the fallback bind groups. Each render call
//! clears the target, draws and copies it into a mapped buffer. The returned
//! pixels are RGBA8, four bytes per pixel, row-major from the top row, with the
//! 256-byte row padding removed. Construction either probes hardware or forces
//! the software fallback, and the `_with_deadline` methods bound the render and
//! readback with a [`RenderDeadline`].

use glam::Vec3;
use occluview_core::{MeshBuilder, Vertex};

use crate::camera::GpuCamera;
use crate::contact_texture::{inert_field_texture, white_base};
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
pub use scene_types::{
    ClippedMeshRequest, ContactPaintSource, CutMeshRequest, PreparedScene,
    PreparedSceneClipRequest, PreparedSceneSource, PreparedSceneTopology, PreparedSceneUpdate,
    PreparedViewportClipRequest, PreparedViewportRequest, SceneDrawEntry,
    SculptSurfaceFeedbackRequest, ThumbnailSpec, ViewportSpec,
};

/// Render-to-texture context with a renderer and cached bind groups.
pub struct Offscreen {
    renderer: Renderer,
    adapter_result: AdapterResult,
    mesh_bind_group: wgpu::BindGroup,
    /// Cached group-2 fallback: white 1x1 base, its sampler and the inert contact-field texel.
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
    ///
    /// Returns [`RenderError::NoAdapter`] when no fallback adapter is available and
    /// [`RenderError::Surface`] when the device or pipelines cannot be created.
    pub async fn new() -> Result<Self, RenderError> {
        let renderer = Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm).await?;
        Ok(Self::from_renderer(renderer, AdapterResult::Fallback))
    }

    /// Create a renderer that probes hardware first and falls back when it cannot draw.
    ///
    /// # Errors
    ///
    /// Returns an error when neither a hardware adapter nor the fallback adapter can be initialized.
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
    ///
    /// Returns an error when the deadline has passed or no adapter satisfying `policy` can be initialized.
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
        let texture_bind_group =
            make_fallback_texture_bind_group(device, queue, renderer.texture_layout());

        Self {
            renderer,
            adapter_result,
            mesh_bind_group,
            texture_bind_group,
        }
    }

    /// Render a 16x16 thumbnail of a known triangle and report whether any pixel
    /// is non-transparent. Returns `false` when the render fails.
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

    /// Render the probe triangle with an unbounded deadline and report the result.
    #[must_use]
    pub async fn can_draw(&self) -> bool {
        self.can_draw_with_deadline(RenderDeadline::unbounded())
            .await
    }

    /// Borrow the underlying renderer.
    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    /// Adapter selected when this renderer was created.
    #[must_use]
    pub const fn adapter_result(&self) -> AdapterResult {
        self.adapter_result
    }

    /// Upload sources into GPU memory for repeated draws.
    #[must_use]
    pub fn prepare_scene(&self, sources: &[PreparedSceneSource<'_>]) -> PreparedScene {
        PreparedScene::prepare(&self.renderer, sources)
    }

    /// Bind group layout expected by per-mesh uniforms.
    pub fn mesh_bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        self.renderer.mesh_bind_group_layout()
    }
}

/// Group-2 bind group: white base, sampler, and inert contact-field texel.
/// The layout declares all three bindings, so binding 2 is always present.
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
