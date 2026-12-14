//! GPU parity test for the brush falloff against occluview_geometry::stamp_weight.

use std::mem::size_of;

use super::{SculptBrushUniform, SculptTipStamp};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FieldProbe {
    offset_radius: [f32; 4],
    axis: [f32; 3],
    tip: u32,
    knife_cross_share: f32,
    cylinder_plateau: f32,
    knife_axis_min_length: f32,
    padding: f32,
}

#[test]
#[allow(clippy::expect_used)]
fn gpu_sculpt_feedback_field_matches_the_kernel_field() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let probes = field_probes(SculptBrushUniform::hidden());
    let renderer = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless adapter");
    let actual = gpu_field_values(&renderer, &probes);
    assert_field_values(&probes, &actual);
}

fn field_probes(brush: SculptBrushUniform) -> [FieldProbe; 12] {
    let mut zero_radius = field_probe(SculptTipStamp::Ball, [0.0; 3], [0.0; 3], brush);
    zero_radius.offset_radius[3] = 0.0;
    let mut sub_tenth_mm_radius =
        field_probe(SculptTipStamp::Ball, [0.000_075, 0.0, 0.0], [0.0; 3], brush);
    sub_tenth_mm_radius.offset_radius[3] = 0.000_05;
    [
        field_probe(SculptTipStamp::Ball, [0.0, 0.0, 0.0], [0.0; 3], brush),
        field_probe(SculptTipStamp::Ball, [0.4, 0.0, 0.0], [0.0; 3], brush),
        field_probe(SculptTipStamp::Ball, [0.9, 0.0, 0.0], [0.0; 3], brush),
        field_probe(
            SculptTipStamp::Knife,
            [0.6, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            brush,
        ),
        field_probe(
            SculptTipStamp::Knife,
            [0.0, 0.5, 0.0],
            [1.0, 0.0, 0.0],
            brush,
        ),
        field_probe(
            SculptTipStamp::Knife,
            [0.0, 0.57, 0.0],
            [1.0, 0.0, 0.0],
            brush,
        ),
        field_probe(SculptTipStamp::Knife, [0.0, 0.6, 0.0], [0.0; 3], brush),
        field_probe(SculptTipStamp::Cylinder, [0.7, 0.0, 0.0], [0.0; 3], brush),
        field_probe(SculptTipStamp::Cylinder, [0.9, 0.0, 0.0], [0.0; 3], brush),
        field_probe(SculptTipStamp::Cylinder, [1.0, 0.0, 0.0], [0.0; 3], brush),
        zero_radius,
        sub_tenth_mm_radius,
    ]
}

// Mirrors `FieldProbe` and calls `sculpt_brush_field`, prepended from
// `shaders/sculpt_field.wgsl`.
const FIELD_PROBE_SHADER_MAIN: &str = r"
struct FieldProbe {
    offset_radius: vec4<f32>,
    axis: vec3<f32>,
    tip: u32,
    knife_cross_share: f32,
    cylinder_plateau: f32,
    knife_axis_min_length: f32,
    padding: f32,
}
@group(0) @binding(0) var<storage, read> probes: array<FieldProbe>;
@group(0) @binding(1) var<storage, read_write> results: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    if index >= arrayLength(&probes) {
        return;
    }
    let probe = probes[index];
    results[index] = sculpt_brush_field(
        probe.tip,
        probe.offset_radius.xyz,
        probe.offset_radius.w,
        probe.axis,
        probe.knife_cross_share,
        probe.cylinder_plateau,
        probe.knife_axis_min_length,
    );
}
";

#[allow(clippy::expect_used)]
fn gpu_field_values(renderer: &crate::Renderer, probes: &[FieldProbe]) -> Vec<f32> {
    use std::sync::mpsc;

    let device = renderer.device();
    let queue = renderer.queue();
    let pipeline = field_probe_pipeline(device);
    let input_bytes: &[u8] = bytemuck::cast_slice(probes);
    let input = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sculpt field probes"),
        size: input_bytes.len() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&input, 0, input_bytes);
    let result_bytes = size_of::<f32>() * probes.len();
    let results = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sculpt field results"),
        size: result_bytes as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sculpt field readback"),
        size: result_bytes as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sculpt field probe bindings"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: results.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("sculpt field parity commands"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sculpt field parity"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(probes.len().div_ceil(64) as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&results, 0, &readback, 0, result_bytes as u64);
    queue.submit(std::iter::once(encoder.finish()));
    let slice = readback.slice(..);
    let (sender, receiver) = mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    receiver
        .recv()
        .expect("GPU map callback")
        .expect("GPU map succeeds");
    assert_eq!(renderer.take_gpu_error(), None, "GPU field probe is valid");
    let mapped = slice.get_mapped_range().expect("read mapped field results");
    let actual = bytemuck::cast_slice(&mapped).to_vec();
    drop(mapped);
    readback.unmap();
    assert_eq!(renderer.take_gpu_error(), None);
    actual
}

#[allow(clippy::expect_used)]
fn field_probe_pipeline(device: &wgpu::Device) -> wgpu::ComputePipeline {
    use std::borrow::Cow;

    let source = format!(
        "{}\n{}",
        include_str!("../../shaders/sculpt_field.wgsl"),
        FIELD_PROBE_SHADER_MAIN
    );
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sculpt field parity test"),
        source: wgpu::ShaderSource::Wgsl(Cow::Owned(source)),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("sculpt field parity test"),
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let pipeline_error = pollster::block_on(error_scope.pop());
    assert!(
        pipeline_error.is_none(),
        "compute field shader: {pipeline_error:?}"
    );
    pipeline
}

#[allow(clippy::expect_used)]
fn assert_field_values(probes: &[FieldProbe], actual: &[f32]) {
    use glam::DVec3;
    use occluview_geometry::stamp_weight;

    assert_eq!(probes.len(), actual.len());
    for (index, (probe, actual)) in probes.iter().zip(actual).enumerate() {
        let offset = DVec3::new(
            f64::from(probe.offset_radius[0]),
            f64::from(probe.offset_radius[1]),
            f64::from(probe.offset_radius[2]),
        );
        let axis = DVec3::new(
            f64::from(probe.axis[0]),
            f64::from(probe.axis[1]),
            f64::from(probe.axis[2]),
        );
        let axis = axis.is_finite().then_some(axis);
        let expected = stamp_weight(
            SculptTipStamp::from_u32(probe.tip).expect("known tip tag"),
            offset,
            offset.length(),
            axis,
            f64::from(probe.offset_radius[3]),
        ) as f32;
        assert!(
            (actual - expected).abs() < 1e-5,
            "field probe {index} returned {actual}, kernel returned {expected}"
        );
    }
}

fn field_probe(
    tip: SculptTipStamp,
    offset: [f32; 3],
    axis: [f32; 3],
    brush: SculptBrushUniform,
) -> FieldProbe {
    FieldProbe {
        offset_radius: [offset[0], offset[1], offset[2], brush.radius],
        axis,
        tip: tip as u32,
        knife_cross_share: brush.knife_cross_share,
        cylinder_plateau: brush.cylinder_plateau,
        knife_axis_min_length: brush.knife_axis_min_length,
        padding: 0.0,
    }
}
