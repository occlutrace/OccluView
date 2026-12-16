use occluview_core::MeshKind;

use super::prepared_scene::draw::uses_blended_pass;
use super::{
    readback::encode_color_readback,
    targets::{
        begin_clear_color_depth_pass, extent, extent_rect, make_color_target,
        make_color_target_extent, make_depth_target, make_depth_target_extent,
        validate_render_extent,
    },
    Offscreen, PreparedScene, PreparedSceneClipRequest, PreparedViewportClipRequest,
    PreparedViewportRequest, RenderDeadline, SceneDrawEntry, ThumbnailSpec, ViewportSpec,
};
use crate::camera::GpuCamera;
use crate::error::RenderError;
use crate::gpu::GpuMesh;

impl Offscreen {
    /// Render an uploaded scene into a viewport with no deadline.
    /// # Errors
    /// [`RenderError::Surface`] on device loss or buffer-map failure.
    pub async fn render_prepared_viewport(
        &self,
        scene: &PreparedScene,
        camera: &GpuCamera,
        spec: ViewportSpec,
    ) -> Result<Vec<u8>, RenderError> {
        self.render_prepared_viewport_with_deadline(
            scene,
            camera,
            spec,
            RenderDeadline::unbounded(),
        )
        .await
    }

    /// Render a multi-mesh scene; opaque entries then blended entries, each pass in slice order.
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure, [`RenderError::ReadbackTimeout`] past `deadline`.
    #[allow(
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_scene_with_deadline(
        &self,
        entries: &[SceneDrawEntry<'_>],
        camera: &GpuCamera,
        spec: ThumbnailSpec,
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        self.ensure_gpu_ready()?;
        let size = u32::from(spec.size_px);
        let device = self.renderer.device();
        let queue = self.renderer.queue();
        validate_render_extent(&device.limits(), size, size)?;

        let (color_texture, color_view) = make_color_target(device, size);
        let (_depth_texture, depth_view) =
            make_depth_target(device, size, self.renderer.depth_format());

        self.renderer.set_point_splat_viewport(size, size);
        self.renderer.set_camera(camera);
        let camera_bg = self.renderer.camera_bind_group();

        let mut uploaded: Vec<(
            GpuMesh,
            wgpu::Buffer,
            wgpu::BindGroup,
            MeshKind,
            Option<&wgpu::BindGroup>,
        )> = Vec::with_capacity(entries.len());
        for entry in entries {
            let gpu_mesh = GpuMesh::upload(device, queue, entry.mesh);
            let uniform_buffer = self.renderer.mesh_uniform_buffer();
            queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(entry.uniform));
            let mesh_bg = self.renderer.mesh_bind_group(&uniform_buffer);
            uploaded.push((
                gpu_mesh,
                uniform_buffer,
                mesh_bg,
                entry.mesh.kind(),
                entry.texture.map(|texture| &texture.bind_group),
            ));
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("occluview offscene encoder"),
        });
        let mut rpass = begin_clear_color_depth_pass(
            &mut encoder,
            &color_view,
            &depth_view,
            spec.background,
            "occluview offscene pass",
        );
        let clip_bg = self.renderer.disabled_clip_bind_group();
        for (index, (gpu_mesh, _, mesh_bg, kind, tex_bg)) in uploaded.iter().enumerate() {
            if uses_blended_pass(entries[index].uniform.opacity) {
                continue;
            }
            let tex_bg = tex_bg.unwrap_or(&self.texture_bind_group);
            self.renderer.draw(
                &mut rpass, &camera_bg, mesh_bg, tex_bg, clip_bg, gpu_mesh, *kind,
            );
        }
        for (index, (gpu_mesh, _, mesh_bg, kind, tex_bg)) in uploaded.iter().enumerate() {
            if !uses_blended_pass(entries[index].uniform.opacity) {
                continue;
            }
            let tex_bg = tex_bg.unwrap_or(&self.texture_bind_group);
            self.renderer.draw_transparent(
                &mut rpass, &camera_bg, mesh_bg, tex_bg, clip_bg, gpu_mesh, *kind,
            );
        }
        drop(rpass);

        let (output_buffer, padded) = encode_color_readback(
            device,
            &mut encoder,
            &color_texture,
            extent(size),
            "occluview offscene readback",
        );
        queue.submit(std::iter::once(encoder.finish()));

        self.read_back(&output_buffer, padded, spec.size_px, deadline)
    }

    /// Render an uploaded scene with a clipping plane.
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure, [`RenderError::ReadbackTimeout`] past the deadline.
    #[allow(
        clippy::too_many_lines,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_prepared_scene_with_clip_with_deadline(
        &self,
        request: PreparedSceneClipRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        self.ensure_gpu_ready()?;
        let PreparedSceneClipRequest {
            scene,
            camera,
            clip,
            spec,
            deadline,
        } = request;
        let size = u32::from(spec.size_px);
        let device = self.renderer.device();
        let queue = self.renderer.queue();
        validate_render_extent(&device.limits(), size, size)?;

        let (color_texture, color_view) = make_color_target(device, size);
        let (_depth_texture, depth_view) =
            make_depth_target(device, size, self.renderer.depth_format());

        self.renderer.set_point_splat_viewport(size, size);
        self.renderer.set_camera(camera);
        let camera_bg = self.renderer.camera_bind_group();

        let clip_buf = self.renderer.clip_uniform_buffer();
        queue.write_buffer(&clip_buf, 0, bytemuck::bytes_of(clip));
        let clip_bg = self.renderer.clip_bind_group(&clip_buf);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("occluview prepared clipped scene encoder"),
        });
        let mut rpass = begin_clear_color_depth_pass(
            &mut encoder,
            &color_view,
            &depth_view,
            spec.background,
            "occluview prepared clipped scene pass",
        );
        scene.draw_with_clip(
            &self.renderer,
            &mut rpass,
            &camera_bg,
            &self.texture_bind_group,
            &clip_bg,
        );
        drop(rpass);

        let (output_buffer, padded) = encode_color_readback(
            device,
            &mut encoder,
            &color_texture,
            extent(size),
            "occluview prepared clipped scene readback",
        );
        queue.submit(std::iter::once(encoder.finish()));

        self.read_back(&output_buffer, padded, spec.size_px, deadline)
    }

    /// Render an uploaded scene into a viewport.
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure, [`RenderError::ReadbackTimeout`] past `deadline`.
    pub async fn render_prepared_viewport_with_deadline(
        &self,
        scene: &PreparedScene,
        camera: &GpuCamera,
        spec: ViewportSpec,
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        self.render_prepared_viewport_with_overlay_with_deadline(PreparedViewportRequest {
            scene,
            overlay: None,
            camera,
            spec,
            deadline,
        })
        .await
    }

    /// Render an uploaded scene and optional overlay into a viewport.
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure, [`RenderError::ReadbackTimeout`] past the deadline.
    #[allow(
        clippy::too_many_lines,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_prepared_viewport_with_overlay_with_deadline(
        &self,
        request: PreparedViewportRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        self.ensure_gpu_ready()?;
        let PreparedViewportRequest {
            scene,
            overlay,
            camera,
            spec,
            deadline,
        } = request;
        let [width_px, height_px] = spec.size_px;
        let width = u32::from(width_px);
        let height = u32::from(height_px);
        let device = self.renderer.device();
        let queue = self.renderer.queue();
        validate_render_extent(&device.limits(), width, height)?;

        let (color_texture, color_view) = make_color_target_extent(device, width, height);
        let (_depth_texture, depth_view) =
            make_depth_target_extent(device, width, height, self.renderer.depth_format());

        self.renderer.set_point_splat_viewport(width, height);
        self.renderer.set_camera(camera);
        let camera_bg = self.renderer.camera_bind_group();

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("occluview prepared viewport encoder"),
        });
        let mut rpass = begin_clear_color_depth_pass(
            &mut encoder,
            &color_view,
            &depth_view,
            spec.background,
            "occluview prepared viewport pass",
        );
        scene.draw(
            &self.renderer,
            &mut rpass,
            &camera_bg,
            &self.texture_bind_group,
        );
        if let Some(overlay) = overlay {
            overlay.draw(
                &self.renderer,
                &mut rpass,
                &camera_bg,
                &self.texture_bind_group,
            );
        }
        drop(rpass);

        let (output_buffer, padded) = encode_color_readback(
            device,
            &mut encoder,
            &color_texture,
            extent_rect(width, height),
            "occluview prepared viewport readback",
        );
        queue.submit(std::iter::once(encoder.finish()));

        self.read_back_extent(&output_buffer, padded, spec.size_px, deadline)
    }

    /// Render a scene, overlay and cut-away ghost; the ghost is depth-tested against the kept side and writes no depth.
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure, [`RenderError::ReadbackTimeout`] past the deadline.
    #[allow(
        clippy::too_many_lines,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_prepared_viewport_with_clip_and_overlay_with_deadline(
        &self,
        request: PreparedViewportClipRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        self.ensure_gpu_ready()?;
        let PreparedViewportClipRequest {
            scene,
            overlay,
            camera,
            clip,
            spec,
            show_ghost,
            deadline,
        } = request;
        let [width_px, height_px] = spec.size_px;
        let width = u32::from(width_px);
        let height = u32::from(height_px);
        let device = self.renderer.device();
        let queue = self.renderer.queue();
        validate_render_extent(&device.limits(), width, height)?;

        let (color_texture, color_view) = make_color_target_extent(device, width, height);
        let (_depth_texture, depth_view) =
            make_depth_target_extent(device, width, height, self.renderer.depth_format());

        self.renderer.set_point_splat_viewport(width, height);
        self.renderer.set_camera(camera);
        let camera_bg = self.renderer.camera_bind_group();

        let clip_buf = self.renderer.clip_uniform_buffer();
        queue.write_buffer(&clip_buf, 0, bytemuck::bytes_of(clip));
        let clip_bg = self.renderer.clip_bind_group(&clip_buf);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("occluview prepared clipped viewport encoder"),
        });
        let mut rpass = begin_clear_color_depth_pass(
            &mut encoder,
            &color_view,
            &depth_view,
            spec.background,
            "occluview prepared clipped viewport pass",
        );
        scene.draw_with_clip(
            &self.renderer,
            &mut rpass,
            &camera_bg,
            &self.texture_bind_group,
            &clip_bg,
        );
        if let Some(overlay) = overlay {
            overlay.draw_with_clip(
                &self.renderer,
                &mut rpass,
                &camera_bg,
                &self.texture_bind_group,
                &clip_bg,
            );
        }
        if show_ghost {
            scene.draw_ghost_side(
                &self.renderer,
                &mut rpass,
                &camera_bg,
                &self.texture_bind_group,
                &clip_bg,
            );
        }
        drop(rpass);

        let (output_buffer, padded) = encode_color_readback(
            device,
            &mut encoder,
            &color_texture,
            extent_rect(width, height),
            "occluview prepared clipped viewport readback",
        );
        queue.submit(std::iter::once(encoder.finish()));

        self.read_back_extent(&output_buffer, padded, spec.size_px, deadline)
    }
}
