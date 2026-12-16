//! Render pipeline descriptors: live mesh (triangle, point splat, transparent,
//! wireframe), cut-view ghost, Sculpt feedback and tool, stencil-face passes
//! and the cap fill.

use std::borrow::Cow;

use crate::gpu::GpuMesh;
use crate::sculpt_cursor::{
    SCULPT_FEEDBACK_SHADER_SRC, tool_vertex_layout as sculpt_tool_vertex_layout,
};

use super::{SCULPT_TOOL_SHADER_SRC, cap_vertex_layout, point_instance_layout};

/// Shared device, shader, layout and attachment formats for pipeline creation.
#[derive(Clone, Copy)]
pub(super) struct PipelineContext<'a> {
    pub(super) device: &'a wgpu::Device,
    pub(super) shader: &'a wgpu::ShaderModule,
    pub(super) layout: &'a wgpu::PipelineLayout,
    pub(super) target_format: wgpu::TextureFormat,
    pub(super) depth_format: wgpu::TextureFormat,
    pub(super) multisample: wgpu::MultisampleState,
}

#[derive(Clone, Copy)]
enum VertexLayoutKind {
    Mesh,
    PointSplat,
    SculptTool,
    Cap,
}

impl VertexLayoutKind {
    fn layout(self) -> wgpu::VertexBufferLayout<'static> {
        match self {
            Self::Mesh => GpuMesh::vertex_layout(),
            Self::PointSplat => point_instance_layout(),
            Self::SculptTool => sculpt_tool_vertex_layout(),
            Self::Cap => cap_vertex_layout(),
        }
    }
}

struct PipelineSpec {
    label: &'static str,
    vertex_entry: &'static str,
    vertex_layout: VertexLayoutKind,
    fragment_entry: &'static str,
    blend: wgpu::BlendState,
    write_mask: wgpu::ColorWrites,
    topology: wgpu::PrimitiveTopology,
    cull_mode: Option<wgpu::Face>,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    stencil: wgpu::StencilState,
}

fn build_pipeline(context: &PipelineContext<'_>, spec: PipelineSpec) -> wgpu::RenderPipeline {
    let vertex_layout = spec.vertex_layout.layout();
    let buffers = [Some(vertex_layout)];
    context
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(spec.label),
            layout: Some(context.layout),
            vertex: wgpu::VertexState {
                module: context.shader,
                entry_point: Some(spec.vertex_entry),
                buffers: &buffers,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: context.shader,
                entry_point: Some(spec.fragment_entry),
                targets: &[Some(wgpu::ColorTargetState {
                    format: context.target_format,
                    blend: Some(spec.blend),
                    write_mask: spec.write_mask,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: spec.topology,
                cull_mode: spec.cull_mode,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: context.depth_format,
                depth_write_enabled: Some(spec.depth_write),
                depth_compare: Some(spec.depth_compare),
                stencil: spec.stencil,
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: context.multisample,
            multiview_mask: None,
            cache: None,
        })
}

pub(super) fn build_sculpt_feedback_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    target_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    let sculpt_feedback_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("occluview sculpt feedback shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SCULPT_FEEDBACK_SHADER_SRC)),
    });
    let context = PipelineContext {
        device,
        shader: &sculpt_feedback_shader,
        layout,
        target_format,
        depth_format,
        multisample,
    };
    // Tint only the depth-tested brush footprint; destination alpha stays.
    build_pipeline(
        &context,
        PipelineSpec {
            label: "occluview sculpt surface feedback pipeline",
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::Mesh,
            fragment_entry: "fs_sculpt_feedback",
            blend: wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            },
            write_mask: wgpu::ColorWrites::RED | wgpu::ColorWrites::GREEN | wgpu::ColorWrites::BLUE,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
        },
    )
}

pub(super) fn build_sculpt_tool_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    target_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    let sculpt_tool_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("occluview sculpt tool shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SCULPT_TOOL_SHADER_SRC)),
    });
    let context = PipelineContext {
        device,
        shader: &sculpt_tool_shader,
        layout,
        target_format,
        depth_format,
        multisample,
    };
    // Depth-tested but never writes depth, so it cannot occlude later draws.
    // It must declare the live pass's depth format.
    build_pipeline(
        &context,
        PipelineSpec {
            label: "occluview sculpt tool volume pipeline",
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::SculptTool,
            fragment_entry: "fs_main",
            blend: wgpu::BlendState::ALPHA_BLENDING,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
        },
    )
}

fn build_stencil_faces_pipeline(
    context: &PipelineContext<'_>,
    label: &'static str,
    cull_mode: wgpu::Face,
    increment: bool,
) -> wgpu::RenderPipeline {
    let active = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: if increment {
            wgpu::StencilOperation::IncrementClamp
        } else {
            wgpu::StencilOperation::DecrementClamp
        },
    };
    let default = wgpu::StencilFaceState::default();
    let (front, back) = if increment {
        (default, active)
    } else {
        (active, default)
    };
    build_pipeline(
        context,
        PipelineSpec {
            label,
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::Mesh,
            fragment_entry: "fs_main",
            blend: wgpu::BlendState::REPLACE,
            write_mask: wgpu::ColorWrites::empty(),
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: Some(cull_mode),
            // Builds only the stencil mask; writing depth would make the
            // opaque pass's `Less` test reject the same surface.
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState {
                front,
                back,
                read_mask: 0xFF,
                write_mask: 0xFF,
            },
        },
    )
}

pub(super) fn build_stencil_back_faces_pipeline(
    context: &PipelineContext<'_>,
) -> wgpu::RenderPipeline {
    build_stencil_faces_pipeline(
        context,
        "occluview stencil-back pipeline",
        wgpu::Face::Front,
        true,
    )
}

pub(super) fn build_stencil_front_faces_pipeline(
    context: &PipelineContext<'_>,
) -> wgpu::RenderPipeline {
    build_stencil_faces_pipeline(
        context,
        "occluview stencil-front pipeline",
        wgpu::Face::Back,
        false,
    )
}

pub(super) fn build_cap_pipeline(context: &PipelineContext<'_>) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        PipelineSpec {
            label: "occluview cap pipeline",
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::Cap,
            fragment_entry: "fs_main",
            blend: wgpu::BlendState::REPLACE,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            depth_write: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState {
                front: wgpu::StencilFaceState {
                    compare: wgpu::CompareFunction::NotEqual,
                    fail_op: wgpu::StencilOperation::Keep,
                    depth_fail_op: wgpu::StencilOperation::Keep,
                    pass_op: wgpu::StencilOperation::Zero,
                },
                back: wgpu::StencilFaceState {
                    compare: wgpu::CompareFunction::NotEqual,
                    fail_op: wgpu::StencilOperation::Keep,
                    depth_fail_op: wgpu::StencilOperation::Keep,
                    pass_op: wgpu::StencilOperation::Zero,
                },
                read_mask: 0xFF,
                write_mask: 0xFF,
            },
        },
    )
}

/// Pipelines that share the four-group mesh layout and the mesh shader.
pub(super) struct LivePipelines {
    pub(super) triangle: wgpu::RenderPipeline,
    pub(super) point: wgpu::RenderPipeline,
    pub(super) transparent_triangle: wgpu::RenderPipeline,
    pub(super) transparent_point: wgpu::RenderPipeline,
    pub(super) wireframe: wgpu::RenderPipeline,
}

pub(super) fn build_live_pipelines(context: &PipelineContext<'_>) -> LivePipelines {
    LivePipelines {
        triangle: build_triangle_pipeline(context),
        point: build_point_pipeline(context),
        transparent_triangle: build_transparent_triangle_pipeline(context),
        transparent_point: build_transparent_point_pipeline(context),
        wireframe: build_wireframe_pipeline(context),
    }
}

fn build_triangle_pipeline(context: &PipelineContext<'_>) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        PipelineSpec {
            label: "occluview mesh pipeline",
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::Mesh,
            fragment_entry: "fs_main",
            blend: wgpu::BlendState::REPLACE,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            depth_write: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
        },
    )
}

fn build_point_pipeline(context: &PipelineContext<'_>) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        PipelineSpec {
            label: "occluview point splat pipeline",
            vertex_entry: "vs_point_splat",
            vertex_layout: VertexLayoutKind::PointSplat,
            fragment_entry: "fs_main",
            // Point shader emits coverage alpha; REPLACE leaves a hard edge.
            blend: wgpu::BlendState::ALPHA_BLENDING,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            depth_write: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
        },
    )
}

fn build_transparent_triangle_pipeline(context: &PipelineContext<'_>) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        PipelineSpec {
            label: "occluview transparent mesh pipeline",
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::Mesh,
            fragment_entry: "fs_main",
            blend: wgpu::BlendState::ALPHA_BLENDING,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
        },
    )
}

fn build_transparent_point_pipeline(context: &PipelineContext<'_>) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        PipelineSpec {
            label: "occluview transparent point splat pipeline",
            vertex_entry: "vs_point_splat",
            vertex_layout: VertexLayoutKind::PointSplat,
            fragment_entry: "fs_main",
            blend: wgpu::BlendState::ALPHA_BLENDING,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
        },
    )
}

fn build_wireframe_pipeline(context: &PipelineContext<'_>) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        PipelineSpec {
            label: "occluview wireframe pipeline",
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::Mesh,
            fragment_entry: "fs_wireframe",
            blend: wgpu::BlendState::ALPHA_BLENDING,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::LineList,
            cull_mode: None,
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
        },
    )
}

/// Build the ghost pipeline; it shares `layout` and `shader` with the mesh pipeline.
pub(super) fn build_ghost_pipeline(context: &PipelineContext<'_>) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        PipelineSpec {
            label: "occluview ghost pipeline",
            vertex_entry: "vs_main",
            vertex_layout: VertexLayoutKind::Mesh,
            fragment_entry: "fs_ghost",
            blend: wgpu::BlendState::ALPHA_BLENDING,
            write_mask: wgpu::ColorWrites::ALL,
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            // Depth-tested against the opaque side, but never writes depth.
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
        },
    )
}
