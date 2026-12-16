//! Offscreen scene and viewport render passes, clipping, overlays, and ghost frames.

use occluview_core::MeshKind;

use super::prepared_scene::draw::uses_blended_pass;
use super::{
    Offscreen, PreparedScene, PreparedSceneClipRequest, PreparedSceneDrawRequest,
    PreparedViewportClipRequest, PreparedViewportRequest, RenderDeadline, SceneDrawEntry,
    ThumbnailSpec, ViewportSpec,
    readback::encode_color_readback,
    targets::{
        begin_clear_color_depth_pass, extent_rect, make_color_target_extent,
        make_depth_target_extent, validate_render_extent,
    },
};
use crate::camera::GpuCamera;
use crate::error::RenderError;
use crate::gpu::GpuMesh;
use crate::pipeline::MeshBindGroups;

struct SceneFrame {
    width: u32,
    height: u32,
    size_px: [u16; 2],
    color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    _depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    camera_bg: wgpu::BindGroup,
}

impl Offscreen {
    fn prepare_scene_frame(
        &self,
        camera: &GpuCamera,
        size_px: [u16; 2],
    ) -> Result<SceneFrame, RenderError> {
        self.ensure_gpu_ready()?;
        let [width_px, height_px] = size_px;
        let width = u32::from(width_px);
        let height = u32::from(height_px);
        let device = self.renderer.device();
        validate_render_extent(&device.limits(), width, height)?;

        let (color_texture, color_view) = make_color_target_extent(device, width, height);
        let (depth_texture, depth_view) =
            make_depth_target_extent(device, width, height, self.renderer.depth_format());

        self.renderer.set_point_splat_viewport(width, height);
        self.renderer.set_camera(camera);
        let camera_bg = self.renderer.camera_bind_group();
        Ok(SceneFrame {
            width,
            height,
            size_px,
            color_texture,
            color_view,
            _depth_texture: depth_texture,
            depth_view,
            camera_bg,
        })
    }

    fn read_scene_frame(
        &self,
        frame: SceneFrame,
        mut encoder: wgpu::CommandEncoder,
        readback_label: &str,
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        let device = self.renderer.device();
        let (output_buffer, padded) = encode_color_readback(
            device,
            &mut encoder,
            &frame.color_texture,
            extent_rect(frame.width, frame.height),
            readback_label,
        );
        self.renderer
            .queue()
            .submit(std::iter::once(encoder.finish()));
        self.read_back_extent(&output_buffer, padded, frame.size_px, deadline)
    }

    fn clipped_scene_request<'a>(
        &'a self,
        frame: &'a SceneFrame,
        clip_bg: &'a wgpu::BindGroup,
    ) -> PreparedSceneDrawRequest<'a> {
        PreparedSceneDrawRequest {
            renderer: &self.renderer,
            camera_bg: &frame.camera_bg,
            fallback_texture_bg: &self.texture_bind_group,
            clip_bg,
        }
    }

    /// Render an uploaded scene into a viewport with no deadline.
    ///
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
    ///
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure,
    /// [`RenderError::ReadbackTimeout`] past `deadline`.
    #[allow(
        unknown_lints,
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
        let frame = self.prepare_scene_frame(camera, [spec.size_px; 2])?;
        let device = self.renderer.device();
        let queue = self.renderer.queue();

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
            &frame.color_view,
            &frame.depth_view,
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
                &mut rpass,
                &MeshBindGroups {
                    camera: &frame.camera_bg,
                    mesh: mesh_bg,
                    texture: tex_bg,
                    clip: clip_bg,
                },
                gpu_mesh,
                *kind,
            );
        }
        for (index, (gpu_mesh, _, mesh_bg, kind, tex_bg)) in uploaded.iter().enumerate() {
            if !uses_blended_pass(entries[index].uniform.opacity) {
                continue;
            }
            let tex_bg = tex_bg.unwrap_or(&self.texture_bind_group);
            self.renderer.draw_transparent(
                &mut rpass,
                &MeshBindGroups {
                    camera: &frame.camera_bg,
                    mesh: mesh_bg,
                    texture: tex_bg,
                    clip: clip_bg,
                },
                gpu_mesh,
                *kind,
            );
        }
        drop(rpass);

        self.read_scene_frame(frame, encoder, "occluview offscene readback", deadline)
    }

    /// Render an uploaded scene with a clipping plane.
    ///
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure,
    /// [`RenderError::ReadbackTimeout`] past the deadline.
    #[allow(
        unknown_lints,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_prepared_scene_with_clip_with_deadline(
        &self,
        request: PreparedSceneClipRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        let PreparedSceneClipRequest {
            scene,
            camera,
            clip,
            spec,
            deadline,
        } = request;
        let frame = self.prepare_scene_frame(camera, [spec.size_px; 2])?;
        let queue = self.renderer.queue();
        let clip_buf = self.renderer.clip_uniform_buffer();
        queue.write_buffer(&clip_buf, 0, bytemuck::bytes_of(clip));
        let clip_bg = self.renderer.clip_bind_group(&clip_buf);

        let mut encoder =
            self.renderer
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("occluview prepared clipped scene encoder"),
                });
        let mut rpass = begin_clear_color_depth_pass(
            &mut encoder,
            &frame.color_view,
            &frame.depth_view,
            spec.background,
            "occluview prepared clipped scene pass",
        );
        scene.draw_with_clip(&mut rpass, self.clipped_scene_request(&frame, &clip_bg));
        drop(rpass);

        self.read_scene_frame(
            frame,
            encoder,
            "occluview prepared clipped scene readback",
            deadline,
        )
    }

    /// Render an uploaded scene into a viewport.
    ///
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure,
    /// [`RenderError::ReadbackTimeout`] past `deadline`.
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
    ///
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure,
    /// [`RenderError::ReadbackTimeout`] past the deadline.
    #[allow(
        unknown_lints,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_prepared_viewport_with_overlay_with_deadline(
        &self,
        request: PreparedViewportRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        let PreparedViewportRequest {
            scene,
            overlay,
            camera,
            spec,
            deadline,
        } = request;
        let frame = self.prepare_scene_frame(camera, spec.size_px)?;
        let mut encoder =
            self.renderer
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("occluview prepared viewport encoder"),
                });
        let mut rpass = begin_clear_color_depth_pass(
            &mut encoder,
            &frame.color_view,
            &frame.depth_view,
            spec.background,
            "occluview prepared viewport pass",
        );
        let draw_request = PreparedSceneDrawRequest {
            renderer: &self.renderer,
            camera_bg: &frame.camera_bg,
            fallback_texture_bg: &self.texture_bind_group,
            clip_bg: self.renderer.disabled_clip_bind_group(),
        };
        scene.draw_with_clip(&mut rpass, draw_request);
        if let Some(overlay) = overlay {
            overlay.draw_with_clip(&mut rpass, draw_request);
        }
        drop(rpass);

        self.read_scene_frame(
            frame,
            encoder,
            "occluview prepared viewport readback",
            deadline,
        )
    }

    /// Render a scene, overlay and cut-away ghost; the ghost is depth-tested
    /// against the kept side and writes no depth.
    ///
    /// # Errors
    /// [`RenderError::Surface`] on device loss or map failure,
    /// [`RenderError::ReadbackTimeout`] past the deadline.
    #[allow(
        unknown_lints,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_prepared_viewport_with_clip_and_overlay_with_deadline(
        &self,
        request: PreparedViewportClipRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        let PreparedViewportClipRequest {
            scene,
            overlay,
            camera,
            clip,
            spec,
            show_ghost,
            deadline,
        } = request;
        let frame = self.prepare_scene_frame(camera, spec.size_px)?;
        let queue = self.renderer.queue();
        let clip_buf = self.renderer.clip_uniform_buffer();
        queue.write_buffer(&clip_buf, 0, bytemuck::bytes_of(clip));
        let clip_bg = self.renderer.clip_bind_group(&clip_buf);

        let mut encoder =
            self.renderer
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("occluview prepared clipped viewport encoder"),
                });
        let mut rpass = begin_clear_color_depth_pass(
            &mut encoder,
            &frame.color_view,
            &frame.depth_view,
            spec.background,
            "occluview prepared clipped viewport pass",
        );
        let draw_request = self.clipped_scene_request(&frame, &clip_bg);
        scene.draw_with_clip(&mut rpass, draw_request);
        if let Some(overlay) = overlay {
            overlay.draw_with_clip(&mut rpass, draw_request);
        }
        if show_ghost {
            scene.draw_ghost_side(&mut rpass, draw_request);
        }
        drop(rpass);

        self.read_scene_frame(
            frame,
            encoder,
            "occluview prepared clipped viewport readback",
            deadline,
        )
    }
}
