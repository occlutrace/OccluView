//! Renderer construction, shared-device setup, pipeline resources, and peer renderers.

use std::{
    borrow::Cow,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use crate::camera::GpuCamera;
use crate::clipping::ClipPlane;
use crate::error::RenderError;
use crate::sculpt_cursor::{
    SculptBrushUniform, SculptToolUniform, SculptToolVertex, unit_tube_geometry,
};

use super::{
    CAP_SHADER_SRC, DEFAULT_POINT_SPLAT_VIEWPORT, GpuErrorLatch, Renderer, SHADER_SRC,
    builders::{
        LivePipelines, PipelineContext, build_cap_pipeline, build_ghost_pipeline,
        build_live_pipelines, build_sculpt_feedback_pipeline, build_sculpt_tool_pipeline,
        build_stencil_back_faces_pipeline, build_stencil_front_faces_pipeline,
    },
    drain_gpu_error,
    layouts::{
        camera_bind_layout, cap_uniform_bind_layout, clip_plane_bind_layout,
        mesh_uniform_bind_layout, sculpt_brush_bind_layout, sculpt_tool_bind_layout,
        texture_bind_layout,
    },
    multisample_state, record_gpu_fault,
};

/// Depth/stencil format of the live render pass.
#[must_use]
pub const fn live_depth_format() -> wgpu::TextureFormat {
    wgpu::TextureFormat::Depth24PlusStencil8
}

impl Renderer {
    /// Create a renderer on an owned device and queue; `target_format` must match
    /// the color attachment.
    ///
    /// # Errors
    /// [`RenderError`] when a pipeline, layout or uniform buffer cannot be created.
    pub fn with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError> {
        Self::with_shared_device(Arc::new(device), Arc::new(queue), target_format)
    }

    /// Create a renderer on a shared device and queue; installs the device-wide
    /// error handlers that [`Renderer::new_peer`] shares.
    /// A second owner renderer on the same device replaces those handlers; create
    /// additional viewports with [`Renderer::new_peer`].
    ///
    /// # Errors
    /// [`RenderError`] when a pipeline, layout or uniform buffer cannot be created.
    pub fn with_shared_device(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError> {
        Self::with_shared_device_sample_count(device, queue, target_format, 1)
    }

    /// Create a renderer with an explicit sample count (0 means 1) matching
    /// eframe's draw pass; installs the device-wide error handlers shared by
    /// [`Renderer::new_peer`].
    /// A second owner renderer on the same device replaces those handlers; create
    /// additional viewports with [`Renderer::new_peer`].
    ///
    /// # Errors
    /// [`RenderError`] when a pipeline, layout or uniform buffer cannot be created.
    pub fn with_shared_device_sample_count(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, RenderError> {
        let depth_format = live_depth_format();
        let sample_count = sample_count.max(1);
        let multisample = multisample_state(sample_count);

        let (gpu_error, gpu_faulted) = install_fault_handlers(&device);

        let layouts = create_pipeline_resources(&device);
        let pipelines =
            create_pipelines(&device, &layouts, target_format, depth_format, multisample);
        ensure_no_gpu_fault(&gpu_error, &gpu_faulted)?;
        let bindings = create_renderer_bindings(&device, &queue, &layouts)?;
        Ok(Self::from_init_parts(RendererInitParts {
            device,
            queue,
            depth_format,
            sample_count,
            gpu_error,
            gpu_faulted,
            layouts,
            pipelines,
            bindings,
        }))
    }

    fn from_init_parts(parts: RendererInitParts) -> Self {
        let RendererInitParts {
            device,
            queue,
            depth_format,
            sample_count,
            gpu_error,
            gpu_faulted,
            layouts,
            pipelines,
            bindings,
        } = parts;
        Self {
            device,
            queue,
            triangle_pipeline: pipelines.triangle_pipeline,
            point_pipeline: pipelines.point_pipeline,
            transparent_pipeline: pipelines.transparent_pipeline,
            transparent_point_pipeline: pipelines.transparent_point_pipeline,
            wireframe_pipeline: pipelines.wireframe_pipeline,
            ghost_pipeline: pipelines.ghost_pipeline,
            sculpt_feedback_pipeline: pipelines.sculpt_feedback_pipeline,
            sculpt_tool_pipeline: pipelines.sculpt_tool_pipeline,
            camera_layout: layouts.camera_layout,
            camera_buffer: bindings.camera_buffer,
            mesh_layout: layouts.mesh_layout,
            texture_layout: layouts.texture_layout,
            clip_layout: layouts.clip_layout,
            sculpt_brush_layout: layouts.sculpt_brush_layout,
            sculpt_tool_layout: layouts.sculpt_tool_layout,
            sculpt_brush_buffer: bindings.sculpt.brush_buffer,
            sculpt_brush_bind_group: bindings.sculpt.brush_bind_group,
            sculpt_tool_buffer: bindings.sculpt.tool_buffer,
            sculpt_tool_bind_group: bindings.sculpt.tool_bind_group,
            sculpt_tool_shape: AtomicU32::new(0),
            sculpt_tool_cone_buffer: bindings.tools.cone_buffer,
            sculpt_tool_cone_vertex_bytes: bindings.tools.cone_vertex_bytes,
            sculpt_tool_cone_index_count: bindings.tools.index_count,
            sculpt_tool_cylinder_buffer: bindings.tools.cylinder_buffer,
            sculpt_tool_cylinder_vertex_bytes: bindings.tools.cylinder_vertex_bytes,
            sculpt_tool_cylinder_index_count: bindings.tools.index_count,
            sculpt_tool_knife_buffer: bindings.tools.knife_buffer,
            sculpt_tool_knife_vertex_bytes: bindings.tools.knife_vertex_bytes,
            sculpt_tool_knife_index_count: bindings.tools.index_count,
            point_splat_viewport_width_bits: AtomicU32::new(
                DEFAULT_POINT_SPLAT_VIEWPORT[0].to_bits(),
            ),
            point_splat_viewport_height_bits: AtomicU32::new(
                DEFAULT_POINT_SPLAT_VIEWPORT[1].to_bits(),
            ),
            disabled_clip_buffer: bindings.disabled_clip_buffer,
            disabled_clip_bind_group: bindings.disabled_clip_bind_group,
            depth_format,
            stencil_back_faces_pipeline: pipelines.stencil_back_faces_pipeline,
            stencil_front_faces_pipeline: pipelines.stencil_front_faces_pipeline,
            cap_pipeline: pipelines.cap_pipeline,
            cap_uniform_layout: layouts.cap_uniform_layout,
            sample_count,
            gpu_error,
            gpu_faulted,
        }
    }

    /// Create a sibling viewport renderer on the same device, queue and fault latch;
    /// errors when the device is faulted.
    ///
    /// # Errors
    /// [`RenderError::Surface`] when the shared device is faulted or pipeline
    /// resources cannot be created.
    pub fn new_peer(&self) -> Result<Self, RenderError> {
        if self.is_gpu_faulted() {
            return Err(RenderError::Surface(
                "cannot create a viewport while the shared GPU device is faulted".into(),
            ));
        }

        let camera_buffer = camera_uniform_buffer(&self.device, "occluview peer camera uniform")?;
        let sculpt = sculpt_uniforms(
            &self.device,
            &self.queue,
            &self.sculpt_brush_layout,
            &self.sculpt_tool_layout,
            "peer ",
        );

        Ok(Self {
            device: Arc::clone(&self.device),
            queue: Arc::clone(&self.queue),
            triangle_pipeline: self.triangle_pipeline.clone(),
            point_pipeline: self.point_pipeline.clone(),
            transparent_pipeline: self.transparent_pipeline.clone(),
            transparent_point_pipeline: self.transparent_point_pipeline.clone(),
            wireframe_pipeline: self.wireframe_pipeline.clone(),
            ghost_pipeline: self.ghost_pipeline.clone(),
            sculpt_feedback_pipeline: self.sculpt_feedback_pipeline.clone(),
            sculpt_tool_pipeline: self.sculpt_tool_pipeline.clone(),
            camera_layout: self.camera_layout.clone(),
            camera_buffer,
            mesh_layout: self.mesh_layout.clone(),
            texture_layout: self.texture_layout.clone(),
            clip_layout: self.clip_layout.clone(),
            sculpt_brush_layout: self.sculpt_brush_layout.clone(),
            sculpt_tool_layout: self.sculpt_tool_layout.clone(),
            sculpt_brush_buffer: sculpt.brush_buffer,
            sculpt_brush_bind_group: sculpt.brush_bind_group,
            sculpt_tool_buffer: sculpt.tool_buffer,
            sculpt_tool_bind_group: sculpt.tool_bind_group,
            sculpt_tool_shape: AtomicU32::new(0),
            sculpt_tool_cone_buffer: self.sculpt_tool_cone_buffer.clone(),
            sculpt_tool_cone_vertex_bytes: self.sculpt_tool_cone_vertex_bytes,
            sculpt_tool_cone_index_count: self.sculpt_tool_cone_index_count,
            sculpt_tool_cylinder_buffer: self.sculpt_tool_cylinder_buffer.clone(),
            sculpt_tool_cylinder_vertex_bytes: self.sculpt_tool_cylinder_vertex_bytes,
            sculpt_tool_cylinder_index_count: self.sculpt_tool_cylinder_index_count,
            sculpt_tool_knife_buffer: self.sculpt_tool_knife_buffer.clone(),
            sculpt_tool_knife_vertex_bytes: self.sculpt_tool_knife_vertex_bytes,
            sculpt_tool_knife_index_count: self.sculpt_tool_knife_index_count,
            point_splat_viewport_width_bits: AtomicU32::new(
                DEFAULT_POINT_SPLAT_VIEWPORT[0].to_bits(),
            ),
            point_splat_viewport_height_bits: AtomicU32::new(
                DEFAULT_POINT_SPLAT_VIEWPORT[1].to_bits(),
            ),
            disabled_clip_buffer: self.disabled_clip_buffer.clone(),
            disabled_clip_bind_group: self.disabled_clip_bind_group.clone(),
            depth_format: self.depth_format,
            stencil_back_faces_pipeline: self.stencil_back_faces_pipeline.clone(),
            stencil_front_faces_pipeline: self.stencil_front_faces_pipeline.clone(),
            cap_pipeline: self.cap_pipeline.clone(),
            cap_uniform_layout: self.cap_uniform_layout.clone(),
            sample_count: self.sample_count,
            gpu_error: Arc::clone(&self.gpu_error),
            gpu_faulted: Arc::clone(&self.gpu_faulted),
        })
    }
}

fn ensure_no_gpu_fault(
    gpu_error: &GpuErrorLatch,
    gpu_faulted: &AtomicBool,
) -> Result<(), RenderError> {
    if !gpu_faulted.load(Ordering::Acquire) {
        return Ok(());
    }
    let message = drain_gpu_error(gpu_error)
        .unwrap_or_else(|| "renderer pipeline or layout validation failed".to_string());
    Err(RenderError::Surface(message))
}

/// Install the uncaptured-error and device-lost handlers, returning their latch and fault flag.
fn install_fault_handlers(device: &wgpu::Device) -> (GpuErrorLatch, Arc<AtomicBool>) {
    let gpu_error: GpuErrorLatch = Arc::new(Mutex::new(None));
    let gpu_faulted = Arc::new(AtomicBool::new(false));
    {
        let sink = Arc::clone(&gpu_error);
        let faulted = Arc::clone(&gpu_faulted);
        device.on_uncaptured_error(Arc::new(move |error| {
            record_gpu_fault(&sink, &faulted, error.to_string());
        }));
    }
    {
        // Device-lost is a fault; `Destroyed` is normal teardown.
        let sink = Arc::clone(&gpu_error);
        let faulted = Arc::clone(&gpu_faulted);
        device.set_device_lost_callback(move |reason, message| {
            if matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                return;
            }
            record_gpu_fault(
                &sink,
                &faulted,
                format!("graphics device lost ({reason:?}): {message}"),
            );
        });
    }
    (gpu_error, gpu_faulted)
}

struct PipelineResources {
    shader: wgpu::ShaderModule,
    cap_shader: wgpu::ShaderModule,
    camera_layout: wgpu::BindGroupLayout,
    mesh_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    clip_layout: wgpu::BindGroupLayout,
    sculpt_brush_layout: wgpu::BindGroupLayout,
    sculpt_tool_layout: wgpu::BindGroupLayout,
    cap_uniform_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    sculpt_feedback_pipeline_layout: wgpu::PipelineLayout,
    sculpt_tool_pipeline_layout: wgpu::PipelineLayout,
    cap_pipeline_layout: wgpu::PipelineLayout,
}

#[expect(clippy::struct_field_names, reason = "one field per render pipeline")]
struct RendererPipelines {
    triangle_pipeline: wgpu::RenderPipeline,
    point_pipeline: wgpu::RenderPipeline,
    transparent_pipeline: wgpu::RenderPipeline,
    transparent_point_pipeline: wgpu::RenderPipeline,
    wireframe_pipeline: wgpu::RenderPipeline,
    ghost_pipeline: wgpu::RenderPipeline,
    sculpt_feedback_pipeline: wgpu::RenderPipeline,
    sculpt_tool_pipeline: wgpu::RenderPipeline,
    stencil_back_faces_pipeline: wgpu::RenderPipeline,
    stencil_front_faces_pipeline: wgpu::RenderPipeline,
    cap_pipeline: wgpu::RenderPipeline,
}

struct RendererBindings {
    camera_buffer: wgpu::Buffer,
    disabled_clip_buffer: wgpu::Buffer,
    disabled_clip_bind_group: wgpu::BindGroup,
    sculpt: SculptUniforms,
    tools: SculptToolBuffers,
}

struct RendererInitParts {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
    gpu_error: GpuErrorLatch,
    gpu_faulted: Arc<AtomicBool>,
    layouts: PipelineResources,
    pipelines: RendererPipelines,
    bindings: RendererBindings,
}

fn create_renderer_bindings(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layouts: &PipelineResources,
) -> Result<RendererBindings, RenderError> {
    let camera_buffer = camera_uniform_buffer(device, "occluview camera uniform")?;
    let (disabled_clip_buffer, disabled_clip_bind_group) = uniform_binding(UniformBinding {
        device,
        queue,
        layout: &layouts.clip_layout,
        buffer_label: "occluview clip plane (disabled)",
        bind_group_label: "occluview clip bind group (disabled)",
        value: &ClipPlane::disabled(),
    });
    let sculpt = sculpt_uniforms(
        device,
        queue,
        &layouts.sculpt_brush_layout,
        &layouts.sculpt_tool_layout,
        "",
    );
    let tools = sculpt_tool_buffers(device, queue);
    Ok(RendererBindings {
        camera_buffer,
        disabled_clip_buffer,
        disabled_clip_bind_group,
        sculpt,
        tools,
    })
}

fn create_pipeline_resources(device: &wgpu::Device) -> PipelineResources {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("occluview mesh shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER_SRC)),
    });

    let camera_layout = camera_bind_layout(device);
    let mesh_layout = mesh_uniform_bind_layout(device);
    let texture_layout = texture_bind_layout(device);
    let clip_layout = clip_plane_bind_layout(device);
    let sculpt_brush_layout = sculpt_brush_bind_layout(device);
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("occluview pipeline layout"),
        bind_group_layouts: &[
            Some(&camera_layout),
            Some(&mesh_layout),
            Some(&texture_layout),
            Some(&clip_layout),
        ],
        immediate_size: 0,
    });
    let sculpt_feedback_pipeline_layout =
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("occluview sculpt feedback pipeline layout"),
            bind_group_layouts: &[
                Some(&camera_layout),
                Some(&mesh_layout),
                Some(&clip_layout),
                Some(&sculpt_brush_layout),
            ],
            immediate_size: 0,
        });
    let sculpt_tool_layout = sculpt_tool_bind_layout(device);
    let sculpt_tool_pipeline_layout =
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("occluview sculpt tool pipeline layout"),
            bind_group_layouts: &[
                Some(&camera_layout),
                Some(&sculpt_tool_layout),
                Some(&clip_layout),
            ],
            immediate_size: 0,
        });

    let cap_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("occluview cap shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(CAP_SHADER_SRC)),
    });
    let cap_uniform_layout = cap_uniform_bind_layout(device);
    let cap_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("occluview cap pipeline layout"),
        bind_group_layouts: &[Some(&camera_layout), Some(&cap_uniform_layout)],
        immediate_size: 0,
    });

    PipelineResources {
        shader,
        cap_shader,
        camera_layout,
        mesh_layout,
        texture_layout,
        clip_layout,
        sculpt_brush_layout,
        sculpt_tool_layout,
        cap_uniform_layout,
        pipeline_layout,
        sculpt_feedback_pipeline_layout,
        sculpt_tool_pipeline_layout,
        cap_pipeline_layout,
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    layouts: &PipelineResources,
    target_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> RendererPipelines {
    let mesh_context = PipelineContext {
        device,
        shader: &layouts.shader,
        layout: &layouts.pipeline_layout,
        target_format,
        depth_format,
        multisample,
    };
    let LivePipelines {
        triangle: triangle_pipeline,
        point: point_pipeline,
        transparent_triangle: transparent_pipeline,
        transparent_point: transparent_point_pipeline,
        wireframe: wireframe_pipeline,
    } = build_live_pipelines(&mesh_context);

    let ghost_pipeline = build_ghost_pipeline(&mesh_context);

    let sculpt_feedback_pipeline = build_sculpt_feedback_pipeline(
        device,
        &layouts.sculpt_feedback_pipeline_layout,
        target_format,
        depth_format,
        multisample,
    );
    let sculpt_tool_pipeline = build_sculpt_tool_pipeline(
        device,
        &layouts.sculpt_tool_pipeline_layout,
        target_format,
        depth_format,
        multisample,
    );

    let stencil_back_faces_pipeline = build_stencil_back_faces_pipeline(&mesh_context);
    let stencil_front_faces_pipeline = build_stencil_front_faces_pipeline(&mesh_context);
    let cap_pipeline = build_cap_pipeline(&PipelineContext {
        device,
        shader: &layouts.cap_shader,
        layout: &layouts.cap_pipeline_layout,
        target_format,
        depth_format,
        multisample,
    });

    RendererPipelines {
        triangle_pipeline,
        point_pipeline,
        transparent_pipeline,
        transparent_point_pipeline,
        wireframe_pipeline,
        ghost_pipeline,
        sculpt_feedback_pipeline,
        sculpt_tool_pipeline,
        stencil_back_faces_pipeline,
        stencil_front_faces_pipeline,
        cap_pipeline,
    }
}

fn camera_uniform_buffer(device: &wgpu::Device, label: &str) -> Result<wgpu::Buffer, RenderError> {
    let size = size_of::<GpuCamera>() as u64;
    if size == 0 {
        return Err(RenderError::Surface("zero-sized camera".into()));
    }
    Ok(device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    }))
}

struct UniformBinding<'a, T> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    layout: &'a wgpu::BindGroupLayout,
    buffer_label: &'a str,
    bind_group_label: &'a str,
    value: &'a T,
}

fn uniform_binding<T: bytemuck::Pod>(
    binding: UniformBinding<'_, T>,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let UniformBinding {
        device,
        queue,
        layout,
        buffer_label,
        bind_group_label,
        value,
    } = binding;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(buffer_label),
        size: size_of::<T>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytemuck::bytes_of(value));
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(bind_group_label),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (buffer, bind_group)
}

struct SculptUniforms {
    brush_buffer: wgpu::Buffer,
    brush_bind_group: wgpu::BindGroup,
    tool_buffer: wgpu::Buffer,
    tool_bind_group: wgpu::BindGroup,
}

fn sculpt_uniforms(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    brush_layout: &wgpu::BindGroupLayout,
    tool_layout: &wgpu::BindGroupLayout,
    prefix: &str,
) -> SculptUniforms {
    let brush_buffer_label = format!("occluview {prefix}sculpt brush uniform");
    let brush_bind_group_label = format!("occluview {prefix}sculpt brush bind group");
    let (brush_buffer, brush_bind_group) = uniform_binding(UniformBinding {
        device,
        queue,
        layout: brush_layout,
        buffer_label: &brush_buffer_label,
        bind_group_label: &brush_bind_group_label,
        value: &SculptBrushUniform::hidden(),
    });
    let tool_buffer_label = format!("occluview {prefix}sculpt tool uniform");
    let tool_bind_group_label = format!("occluview {prefix}sculpt tool bind group");
    let (tool_buffer, tool_bind_group) = uniform_binding(UniformBinding {
        device,
        queue,
        layout: tool_layout,
        buffer_label: &tool_buffer_label,
        bind_group_label: &tool_bind_group_label,
        value: &SculptToolUniform::hidden(),
    });
    SculptUniforms {
        brush_buffer,
        brush_bind_group,
        tool_buffer,
        tool_bind_group,
    }
}

struct SculptToolBuffers {
    cone_buffer: wgpu::Buffer,
    cone_vertex_bytes: u64,
    cylinder_buffer: wgpu::Buffer,
    cylinder_vertex_bytes: u64,
    knife_buffer: wgpu::Buffer,
    knife_vertex_bytes: u64,
    index_count: u32,
}

fn sculpt_tool_buffers(device: &wgpu::Device, queue: &wgpu::Queue) -> SculptToolBuffers {
    // All tool shapes draw this unit-cylinder profile; the shader derives the shape.
    let (tool_vertices, tool_indices) = unit_tube_geometry();
    let (cone_buffer, cone_vertex_bytes) = upload_sculpt_tool_buffer(
        device,
        queue,
        "occluview sculpt cone buffer",
        &tool_vertices,
        &tool_indices,
    );
    let (cylinder_buffer, cylinder_vertex_bytes) = upload_sculpt_tool_buffer(
        device,
        queue,
        "occluview sculpt cylinder buffer",
        &tool_vertices,
        &tool_indices,
    );
    let (knife_buffer, knife_vertex_bytes) = upload_sculpt_tool_buffer(
        device,
        queue,
        "occluview sculpt knife buffer",
        &tool_vertices,
        &tool_indices,
    );
    SculptToolBuffers {
        cone_buffer,
        cone_vertex_bytes,
        cylinder_buffer,
        cylinder_vertex_bytes,
        knife_buffer,
        knife_vertex_bytes,
        index_count: u32::try_from(tool_indices.len()).unwrap_or(u32::MAX),
    }
}

/// Upload vertices followed by indices into one buffer; returns the vertex byte length.
fn upload_sculpt_tool_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    vertices: &[SculptToolVertex],
    indices: &[u32],
) -> (wgpu::Buffer, u64) {
    let vertex_bytes = bytemuck::cast_slice(vertices);
    let index_bytes = bytemuck::cast_slice(indices);
    let vertex_size = vertex_bytes.len() as u64;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: vertex_size + index_bytes.len() as u64,
        usage: wgpu::BufferUsages::VERTEX
            | wgpu::BufferUsages::INDEX
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, vertex_bytes);
    queue.write_buffer(&buffer, vertex_size, index_bytes);
    (buffer, vertex_size)
}
