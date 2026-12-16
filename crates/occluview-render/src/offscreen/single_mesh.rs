//! Single-mesh offscreen rendering, cut views, clipped meshes, and cross-section caps.

use occluview_core::{Mesh, MeshKind};

use super::{
    ClippedMeshRequest, CutMeshRequest, Offscreen, RenderDeadline, ThumbnailSpec,
    readback::encode_color_readback,
    targets::{
        RenderTargets, begin_clear_color_depth_pass, extent, make_color_target, make_depth_target,
        validate_render_extent,
    },
};
use crate::camera::GpuCamera;
use crate::clipping::{CutViewSpec, cap_quad};
use crate::cut_camera::cut_view_camera;
use crate::error::RenderError;
use crate::gpu::GpuMesh;
use crate::pipeline::MeshBindGroups;

struct SingleMeshFrame<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    size: u32,
    color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    _depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    gpu_mesh: GpuMesh,
    camera_bg: wgpu::BindGroup,
}

struct OffscreenMeshPass<'a> {
    targets: RenderTargets<'a>,
    bindings: MeshBindGroups<'a>,
    mesh: &'a GpuMesh,
    kind: MeshKind,
    background: [f64; 4],
}

struct CutCapPass<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    targets: RenderTargets<'a>,
    camera_bg: &'a wgpu::BindGroup,
    mesh: &'a Mesh,
    cut: &'a CutViewSpec,
    half_extent: f32,
}

impl Offscreen {
    fn prepare_single_mesh<'a>(
        &'a self,
        mesh: &Mesh,
        camera: &GpuCamera,
        spec: ThumbnailSpec,
    ) -> Result<SingleMeshFrame<'a>, RenderError> {
        self.ensure_gpu_ready()?;
        let size = u32::from(spec.size_px);
        let device = self.renderer.device();
        let queue = self.renderer.queue();
        validate_render_extent(&device.limits(), size, size)?;

        let (color_texture, color_view) = make_color_target(device, size);
        let (depth_texture, depth_view) =
            make_depth_target(device, size, self.renderer.depth_format());

        let gpu_mesh = GpuMesh::upload(device, queue, mesh);
        self.renderer.set_point_splat_viewport(size, size);
        self.renderer.set_camera(camera);
        let camera_bg = self.renderer.camera_bind_group();
        Ok(SingleMeshFrame {
            device,
            queue,
            size,
            color_texture,
            color_view,
            _depth_texture: depth_texture,
            depth_view,
            gpu_mesh,
            camera_bg,
        })
    }

    /// Render `mesh` with the given camera into an RGBA8 buffer; the camera must frame it.
    ///
    /// # Errors
    /// Returns [`RenderError`] on device loss, map failure or readback timeout.
    #[allow(
        unknown_lints,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_with_deadline(
        &self,
        mesh: &Mesh,
        camera: &GpuCamera,
        spec: ThumbnailSpec,
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        let frame = self.prepare_single_mesh(mesh, camera, spec)?;
        let pass = OffscreenMeshPass {
            targets: RenderTargets {
                color: &frame.color_view,
                depth: &frame.depth_view,
            },
            bindings: MeshBindGroups {
                camera: &frame.camera_bg,
                mesh: &self.mesh_bind_group,
                texture: &self.texture_bind_group,
                clip: self.renderer.disabled_clip_bind_group(),
            },
            mesh: &frame.gpu_mesh,
            kind: mesh.kind(),
            background: spec.background,
        };
        let mut encoder = frame
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("occluview offscreen encoder"),
            });
        self.encode_single_mesh_pass(&mut encoder, &pass);
        let (output_buffer, padded) = encode_color_readback(
            frame.device,
            &mut encoder,
            &frame.color_texture,
            extent(frame.size),
            "occluview offscreen readback",
        );
        frame.queue.submit(std::iter::once(encoder.finish()));

        self.read_back(&output_buffer, padded, spec.size_px, deadline)
    }

    /// Render `mesh` with an active clip plane.
    ///
    /// # Errors
    /// Returns [`RenderError`] on device loss, map failure or readback timeout.
    #[allow(
        unknown_lints,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_clipped_with_deadline(
        &self,
        request: ClippedMeshRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        let ClippedMeshRequest {
            mesh,
            camera,
            clip,
            spec,
            deadline,
        } = request;
        let frame = self.prepare_single_mesh(mesh, camera, spec)?;
        let clip_buf = self.renderer.clip_uniform_buffer();
        frame
            .queue
            .write_buffer(&clip_buf, 0, bytemuck::bytes_of(clip));
        let clip_bg = self.renderer.clip_bind_group(&clip_buf);

        let mut encoder = frame
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("occluview clipped encoder"),
            });
        {
            let mut rpass = begin_clear_color_depth_pass(
                &mut encoder,
                &frame.color_view,
                &frame.depth_view,
                spec.background,
                "occluview clipped pass",
            );
            let bindings = MeshBindGroups {
                camera: &frame.camera_bg,
                mesh: &self.mesh_bind_group,
                texture: &self.texture_bind_group,
                clip: &clip_bg,
            };
            self.renderer
                .draw(&mut rpass, &bindings, &frame.gpu_mesh, mesh.kind());
        }
        let (output_buffer, padded) = encode_color_readback(
            frame.device,
            &mut encoder,
            &frame.color_texture,
            extent(frame.size),
            "occluview clipped readback",
        );
        frame.queue.submit(std::iter::once(encoder.finish()));

        self.read_back(&output_buffer, padded, spec.size_px, deadline)
    }

    /// Render a cut view with an auto-framed orthographic camera.
    ///
    /// # Errors
    /// Returns [`RenderError`] on device loss, map failure or readback timeout.
    pub async fn render_cut_view_with_deadline(
        &self,
        mesh: &Mesh,
        cut: &CutViewSpec,
        spec: ThumbnailSpec,
        deadline: RenderDeadline,
    ) -> Result<Vec<u8>, RenderError> {
        let bbox = mesh.bbox();
        let camera = cut_view_camera(&cut.plane, bbox);
        // Twice the half diagonal covers any plane through the bounds.
        let half_extent = if bbox.is_empty() {
            0.0
        } else {
            bbox.half_diagonal() * 2.0
        };
        self.render_with_cut_with_deadline(CutMeshRequest {
            mesh,
            camera: &camera,
            cut,
            half_extent,
            spec,
            deadline,
        })
        .await
    }

    /// Render `mesh` with the cut plane applied; a triangle mesh's cross-section is
    /// capped unless `cut.show_hollow` is set.
    ///
    /// # Errors
    /// Returns [`RenderError`] on device loss, map failure or readback timeout.
    #[allow(
        unknown_lints,
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "preserve the lazy async renderer API and first-poll execution boundary"
    )]
    pub async fn render_with_cut_with_deadline(
        &self,
        request: CutMeshRequest<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        let CutMeshRequest {
            mesh,
            camera,
            cut,
            half_extent,
            spec,
            deadline,
        } = request;
        let frame = self.prepare_single_mesh(mesh, camera, spec)?;
        let clip_buf = self.renderer.clip_uniform_buffer();
        frame
            .queue
            .write_buffer(&clip_buf, 0, bytemuck::bytes_of(&cut.plane));
        let clip_bg = self.renderer.clip_bind_group(&clip_buf);

        let mut encoder = frame
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("occluview cut encoder"),
            });
        let targets = RenderTargets {
            color: &frame.color_view,
            depth: &frame.depth_view,
        };
        let pass = OffscreenMeshPass {
            targets,
            bindings: MeshBindGroups {
                camera: &frame.camera_bg,
                mesh: &self.mesh_bind_group,
                texture: &self.texture_bind_group,
                clip: &clip_bg,
            },
            mesh: &frame.gpu_mesh,
            kind: mesh.kind(),
            background: spec.background,
        };
        let solid_cap =
            mesh.kind() == MeshKind::TriangleMesh && cut.plane.enabled != 0 && !cut.show_hollow;
        if solid_cap {
            self.encode_cut_stencil_mask(&mut encoder, &pass);
            self.encode_cut_cap(
                &mut encoder,
                &CutCapPass {
                    device: frame.device,
                    queue: frame.queue,
                    targets,
                    camera_bg: &frame.camera_bg,
                    mesh,
                    cut,
                    half_extent,
                },
            );
        }
        self.encode_cut_shaded_pass(&mut encoder, &pass, solid_cap);

        let (output_buffer, padded) = encode_color_readback(
            frame.device,
            &mut encoder,
            &frame.color_texture,
            extent(frame.size),
            "occluview cut readback",
        );
        frame.queue.submit(std::iter::once(encoder.finish()));

        self.read_back(&output_buffer, padded, spec.size_px, deadline)
    }

    fn encode_cut_stencil_mask(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pass: &OffscreenMeshPass<'_>,
    ) {
        let background = pass.background;
        for (index, pipeline) in [
            &self.renderer.stencil_back_faces_pipeline,
            &self.renderer.stencil_front_faces_pipeline,
        ]
        .iter()
        .enumerate()
        {
            let color_load = if index == 0 {
                wgpu::LoadOp::Clear(wgpu::Color {
                    r: background[0],
                    g: background[1],
                    b: background[2],
                    a: background[3],
                })
            } else {
                wgpu::LoadOp::Load
            };
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("occluview stencil pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: pass.targets.color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: color_load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: pass.targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        // Pass 2 consumes pass 1's mask; clearing here would zero the cap test.
                        load: if index == 0 {
                            wgpu::LoadOp::Clear(0)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(pipeline);
            rpass.set_bind_group(0, pass.bindings.camera, &[]);
            rpass.set_bind_group(1, pass.bindings.mesh, &[]);
            rpass.set_bind_group(2, pass.bindings.texture, &[]);
            rpass.set_bind_group(3, pass.bindings.clip, &[]);
            pass.mesh.draw(&mut rpass, pass.kind);
            drop(rpass);
        }
    }

    fn encode_cut_shaded_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pass: &OffscreenMeshPass<'_>,
        solid_cap: bool,
    ) {
        let background = pass.background;
        let color_load = if solid_cap {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(wgpu::Color {
                r: background[0],
                g: background[1],
                b: background[2],
                a: background[3],
            })
        };
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("occluview cut shaded pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: pass.targets.color,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: color_load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: pass.targets.depth,
                depth_ops: Some(wgpu::Operations {
                    // A solid cap writes cut-plane depth, which hides the shaded pass behind it.
                    load: if solid_cap {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(1.0)
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: if solid_cap {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(0)
                    },
                    store: wgpu::StoreOp::Store,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.renderer
            .draw(&mut rpass, &pass.bindings, pass.mesh, pass.kind);
    }

    fn encode_cut_cap(&self, encoder: &mut wgpu::CommandEncoder, pass: &CutCapPass<'_>) {
        let center = pass.mesh.bbox().center().to_array();
        if !pass.half_extent.is_finite() || center.iter().any(|value| !value.is_finite()) {
            return;
        }
        let (cap_verts, cap_indices) = cap_quad(&pass.cut.plane, center, pass.half_extent);
        let cap_vertex_buffer = pass.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occluview cap vertex buffer"),
            size: (cap_verts.len() * 12) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        pass.queue
            .write_buffer(&cap_vertex_buffer, 0, bytemuck::cast_slice(&cap_verts));
        let cap_index_buffer = pass.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occluview cap index buffer"),
            size: (cap_indices.len() * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        pass.queue
            .write_buffer(&cap_index_buffer, 0, bytemuck::cast_slice(&cap_indices));
        let cap_color_buffer = pass.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occluview cap color uniform"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        pass.queue.write_buffer(
            &cap_color_buffer,
            0,
            bytemuck::cast_slice(&pass.cut.cap_color),
        );
        let cap_bg = pass.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("occluview cap bind group"),
            layout: &self.renderer.cap_uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cap_color_buffer.as_entire_binding(),
            }],
        });
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("occluview cap pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: pass.targets.color,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: pass.targets.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rpass.set_pipeline(&self.renderer.cap_pipeline);
        rpass.set_bind_group(0, pass.camera_bg, &[]);
        rpass.set_bind_group(1, &cap_bg, &[]);
        rpass.set_vertex_buffer(0, cap_vertex_buffer.slice(..));
        rpass.set_index_buffer(cap_index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        rpass.draw_indexed(0..cap_indices.len() as u32, 0, 0..1);
        drop(rpass);
    }

    fn encode_single_mesh_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pass: &OffscreenMeshPass<'_>,
    ) {
        let mut rpass = begin_clear_color_depth_pass(
            encoder,
            pass.targets.color,
            pass.targets.depth,
            pass.background,
            "occluview offscreen pass",
        );
        self.renderer
            .draw(&mut rpass, &pass.bindings, pass.mesh, pass.kind);
    }
}
