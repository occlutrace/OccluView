use std::{
    borrow::Cow,
    sync::{
        atomic::{AtomicBool, AtomicU32},
        Arc, Mutex,
    },
};

use crate::camera::GpuCamera;
use crate::clipping::ClipPlane;
use crate::error::RenderError;
use crate::sculpt_cursor::{
    unit_tube_geometry, SculptBrushUniform, SculptToolUniform, SculptToolVertex,
};

use super::{
    builders::{
        build_cap_pipeline, build_ghost_pipeline, build_live_pipelines,
        build_sculpt_feedback_pipeline, build_sculpt_tool_pipeline,
        build_stencil_back_faces_pipeline, build_stencil_front_faces_pipeline, LivePipelines,
    },
    layouts::{
        camera_bind_layout, cap_uniform_bind_layout, clip_plane_bind_layout,
        mesh_uniform_bind_layout, sculpt_brush_bind_layout, sculpt_tool_bind_layout,
        texture_bind_layout,
    },
    multisample_state, Renderer, CAP_SHADER_SRC, DEFAULT_POINT_SPLAT_VIEWPORT, SHADER_SRC,
};

/// Depth/stencil format of the live render pass.
#[must_use]
pub const fn live_depth_format() -> wgpu::TextureFormat {
    wgpu::TextureFormat::Depth24PlusStencil8
}

impl Renderer {
    /// Create a headless renderer on the fallback (software or virtual) adapter.
    pub async fn new_headless(target_format: wgpu::TextureFormat) -> Result<Self, RenderError> {
        Self::new_headless_with(target_format, true, None).await
    }

    /// Create a headless renderer on one explicit adapter kind; errors when it is missing or differs.
    pub(crate) async fn new_headless_on_adapter(
        target_format: wgpu::TextureFormat,
        expected: crate::offscreen::AdapterResult,
    ) -> Result<Self, RenderError> {
        let force_fallback_adapter = matches!(expected, crate::offscreen::AdapterResult::Fallback);
        Self::new_headless_with(target_format, force_fallback_adapter, Some(expected)).await
    }

    async fn new_headless_with(
        target_format: wgpu::TextureFormat,
        force_fallback_adapter: bool,
        expected: Option<crate::offscreen::AdapterResult>,
    ) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: if force_fallback_adapter {
                    wgpu::PowerPreference::LowPower
                } else {
                    wgpu::PowerPreference::HighPerformance
                },
                force_fallback_adapter,
                compatible_surface: None,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|_| RenderError::NoAdapter)?;
        // Reject a mismatched adapter before creating any device.
        let adapter_result =
            crate::offscreen::adapter_result_for_device_type(adapter.get_info().device_type);
        if expected.is_some_and(|required| required != adapter_result) {
            return Err(RenderError::NoAdapter);
        }

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("occluview headless device"),
                required_features: wgpu::Features::empty(),
                // `downlevel_defaults` caps textures at 2048 px; raise the limits to the adapter's.
                required_limits: wgpu::Limits {
                    max_buffer_size: adapter.limits().max_buffer_size,
                    ..wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits())
                },
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|e| RenderError::Surface(e.to_string()))?;

        Self::with_device(device, queue, target_format)
    }

    /// Create a renderer on an owned device and queue; `target_format` must match the color attachment.
    pub fn with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError> {
        Self::with_shared_device(Arc::new(device), Arc::new(queue), target_format)
    }

    /// Create a renderer on a device and queue shared behind `Arc`.
    pub fn with_shared_device(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError> {
        Self::with_shared_device_sample_count(device, queue, target_format, 1)
    }

    /// Create a renderer with an explicit sample count, which must match the pass eframe
    /// creates; 0 means 1.
    #[allow(clippy::too_many_lines)]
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

        let layouts = create_pipeline_layouts(&device);
        let pipelines = create_pipelines(
            &device,
            &layouts,
            target_format,
            depth_format,
            multisample,
        );
        let PipelineLayouts {
            camera_layout,
            mesh_layout,
            texture_layout,
            clip_layout,
            sculpt_brush_layout,
            sculpt_tool_layout,
            cap_uniform_layout,
            ..
        } = layouts;
        let RendererPipelines {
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
        } = pipelines;

        let camera_buffer = camera_uniform_buffer(&device, "occluview camera uniform")?;

        let (disabled_clip_buffer, disabled_clip_bind_group) = uniform_binding(
            &device,
            &queue,
            &clip_layout,
            "occluview clip plane (disabled)",
            "occluview clip bind group (disabled)",
            &ClipPlane::disabled(),
        );

        let (sculpt_brush_buffer, sculpt_brush_bind_group) = uniform_binding(
            &device,
            &queue,
            &sculpt_brush_layout,
            "occluview sculpt brush uniform",
            "occluview sculpt brush bind group",
            &SculptBrushUniform::hidden(),
        );

        let (sculpt_tool_buffer, sculpt_tool_bind_group) = uniform_binding(
            &device,
            &queue,
            &sculpt_tool_layout,
            "occluview sculpt tool uniform",
            "occluview sculpt tool bind group",
            &SculptToolUniform::hidden(),
        );

        // All tool shapes draw this unit-cylinder profile; the shader derives the shape.
        let (tool_vertices, tool_indices) = unit_tube_geometry();
        let (sculpt_tool_cone_buffer, sculpt_tool_cone_vertex_bytes) = upload_sculpt_tool_buffer(
            &device,
            &queue,
            "occluview sculpt cone buffer",
            &tool_vertices,
            &tool_indices,
        );
        let (sculpt_tool_cylinder_buffer, sculpt_tool_cylinder_vertex_bytes) =
            upload_sculpt_tool_buffer(
                &device,
                &queue,
                "occluview sculpt cylinder buffer",
                &tool_vertices,
                &tool_indices,
            );
        let (sculpt_tool_knife_buffer, sculpt_tool_knife_vertex_bytes) = upload_sculpt_tool_buffer(
            &device,
            &queue,
            "occluview sculpt knife buffer",
            &tool_vertices,
            &tool_indices,
        );

        Ok(Self {
            device,
            queue,
            triangle_pipeline,
            point_pipeline,
            transparent_pipeline,
            transparent_point_pipeline,
            wireframe_pipeline,
            ghost_pipeline,
            sculpt_feedback_pipeline,
            sculpt_tool_pipeline,
            camera_layout,
            camera_buffer,
            mesh_layout,
            texture_layout,
            clip_layout,
            sculpt_brush_layout,
            sculpt_tool_layout,
            sculpt_brush_buffer,
            sculpt_brush_bind_group,
            sculpt_tool_buffer,
            sculpt_tool_bind_group,
            sculpt_tool_shape: AtomicU32::new(0),
            sculpt_tool_cone_buffer,
            sculpt_tool_cone_vertex_bytes,
            sculpt_tool_cone_index_count: u32::try_from(tool_indices.len()).unwrap_or(u32::MAX),
            sculpt_tool_cylinder_buffer,
            sculpt_tool_cylinder_vertex_bytes,
            sculpt_tool_cylinder_index_count: u32::try_from(tool_indices.len()).unwrap_or(u32::MAX),
            sculpt_tool_knife_buffer,
            sculpt_tool_knife_vertex_bytes,
            sculpt_tool_knife_index_count: u32::try_from(tool_indices.len()).unwrap_or(u32::MAX),
            point_splat_viewport_width_bits: AtomicU32::new(
                DEFAULT_POINT_SPLAT_VIEWPORT[0].to_bits(),
            ),
            point_splat_viewport_height_bits: AtomicU32::new(
                DEFAULT_POINT_SPLAT_VIEWPORT[1].to_bits(),
            ),
            disabled_clip_buffer,
            disabled_clip_bind_group,
            depth_format,
            stencil_back_faces_pipeline,
            stencil_front_faces_pipeline,
            cap_pipeline,
            cap_uniform_layout,
            sample_count,
            gpu_error,
            gpu_faulted,
        })
    }

    /// Create a sibling viewport renderer on the same device and queue; errors if it is faulted.
    pub fn new_peer(&self) -> Result<Self, RenderError> {
        if self.is_gpu_faulted() {
            return Err(RenderError::Surface(
                "cannot create a viewport while the shared GPU device is faulted".into(),
            ));
        }

        let camera_buffer = camera_uniform_buffer(&self.device, "occluview peer camera uniform")?;
        let (sculpt_brush_buffer, sculpt_brush_bind_group) = uniform_binding(
            &self.device,
            &self.queue,
            &self.sculpt_brush_layout,
            "occluview peer sculpt brush uniform",
            "occluview peer sculpt brush bind group",
            &SculptBrushUniform::hidden(),
        );

        let (sculpt_tool_buffer, sculpt_tool_bind_group) = uniform_binding(
            &self.device,
            &self.queue,
            &self.sculpt_tool_layout,
            "occluview peer sculpt tool uniform",
            "occluview peer sculpt tool bind group",
            &SculptToolUniform::hidden(),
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
            sculpt_brush_buffer,
            sculpt_brush_bind_group,
            sculpt_tool_buffer,
            sculpt_tool_bind_group,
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

/// Install the uncaptured-error and device-lost handlers, returning their latch and fault flag.
fn install_fault_handlers(device: &wgpu::Device) -> (super::GpuErrorLatch, Arc<AtomicBool>) {
    let gpu_error: super::GpuErrorLatch = Arc::new(Mutex::new(None));
    let gpu_faulted = Arc::new(AtomicBool::new(false));
    {
        let sink = Arc::clone(&gpu_error);
        let faulted = Arc::clone(&gpu_faulted);
        device.on_uncaptured_error(Arc::new(move |error| {
            super::record_gpu_fault(&sink, &faulted, error.to_string());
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
            super::record_gpu_fault(
                &sink,
                &faulted,
                format!("graphics device lost ({reason:?}): {message}"),
            );
        });
    }
    (gpu_error, gpu_faulted)
}

struct PipelineLayouts {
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

fn create_pipeline_layouts(device: &wgpu::Device) -> PipelineLayouts {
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

    PipelineLayouts {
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
    layouts: &PipelineLayouts,
    target_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> RendererPipelines {
    let LivePipelines {
        triangle: triangle_pipeline,
        point: point_pipeline,
        transparent_triangle: transparent_pipeline,
        transparent_point: transparent_point_pipeline,
        wireframe: wireframe_pipeline,
    } = build_live_pipelines(
        device,
        &layouts.pipeline_layout,
        &layouts.shader,
        target_format,
        depth_format,
        multisample,
    );

    let ghost_pipeline = build_ghost_pipeline(
        device,
        &layouts.pipeline_layout,
        &layouts.shader,
        target_format,
        depth_format,
        multisample,
    );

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

    let stencil_back_faces_pipeline = build_stencil_back_faces_pipeline(
        device,
        &layouts.shader,
        &layouts.pipeline_layout,
        target_format,
        depth_format,
        multisample,
    );
    let stencil_front_faces_pipeline = build_stencil_front_faces_pipeline(
        device,
        &layouts.shader,
        &layouts.pipeline_layout,
        target_format,
        depth_format,
        multisample,
    );
    let cap_pipeline = build_cap_pipeline(
        device,
        &layouts.cap_shader,
        &layouts.cap_pipeline_layout,
        target_format,
        depth_format,
        multisample,
    );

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

#[allow(clippy::too_many_arguments)]
fn uniform_binding<T: bytemuck::Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    buffer_label: &str,
    bind_group_label: &str,
    value: &T,
) -> (wgpu::Buffer, wgpu::BindGroup) {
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
