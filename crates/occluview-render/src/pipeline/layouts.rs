//! Bind-group layouts for camera, mesh, sculpt, clipping, texture, and cap uniforms.

use std::mem::size_of;

use crate::clipping::ClipPlane;
use crate::mesh_uniform::GpuMeshUniform;
use crate::sculpt_cursor::{SculptBrushUniform, SculptToolUniform};

fn uniform_bind_layout(
    device: &wgpu::Device,
    label: &str,
    visibility: wgpu::ShaderStages,
    min_binding_size: Option<wgpu::BufferSize>,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size,
            },
            count: None,
        }],
    })
}

pub(super) fn camera_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    uniform_bind_layout(
        device,
        "occluview camera layout",
        wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        None,
    )
}

pub(super) fn mesh_uniform_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    uniform_bind_layout(
        device,
        "occluview mesh uniform layout",
        wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        wgpu::BufferSize::new(size_of::<GpuMeshUniform>() as u64),
    )
}

pub(super) fn sculpt_brush_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    uniform_bind_layout(
        device,
        "occluview sculpt brush layout",
        wgpu::ShaderStages::FRAGMENT,
        wgpu::BufferSize::new(size_of::<SculptBrushUniform>() as u64),
    )
}

pub(super) fn sculpt_tool_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    uniform_bind_layout(
        device,
        "occluview sculpt tool layout",
        wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        wgpu::BufferSize::new(size_of::<SculptToolUniform>() as u64),
    )
}

pub(super) fn clip_plane_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    uniform_bind_layout(
        device,
        "occluview clip plane layout",
        wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        wgpu::BufferSize::new(size_of::<ClipPlane>() as u64),
    )
}

pub(super) fn texture_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("occluview texture layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

pub(super) fn cap_uniform_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    uniform_bind_layout(
        device,
        "occluview cap color layout",
        wgpu::ShaderStages::FRAGMENT,
        wgpu::BufferSize::new(16),
    )
}
