use super::readback::draw_sculpt_into_a_live_shaped_pass;

/// Asserts the live pass keeps `Depth24PlusStencil8`.
#[test]
#[allow(clippy::expect_used)]
fn sculpt_tool_pipeline_is_compatible_with_the_live_depth_pass() {
    let renderer = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");

    assert_eq!(
        renderer.depth_format(),
        wgpu::TextureFormat::Depth24PlusStencil8,
        "the live pass is Depth24PlusStencil8, so every pipeline in it must declare the same"
    );
    draw_sculpt_into_a_live_shaped_pass(&renderer);
}

#[test]
#[allow(clippy::expect_used)]
fn sculpt_tool_pipeline_is_compatible_with_a_multisampled_live_pass() {
    let single = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");
    let device = std::sync::Arc::clone(&single.device);
    let queue = std::sync::Arc::clone(&single.queue);

    // Skip when the adapter cannot create 4x targets.
    let size = wgpu::Extent3d {
        width: 32,
        height: 24,
        depth_or_array_layers: 1,
    };
    let probe = |label: &'static str, format: wgpu::TextureFormat| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        texture
    };
    let color_probe = probe(
        "live multisample color probe",
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let depth_probe = probe("live multisample depth probe", crate::live_depth_format());
    drop((color_probe, depth_probe));
    if let Some(error) = single.take_gpu_error() {
        // This adapter does not use the multisampled profile; the single-sample test covers it.
        let reason = format!("adapter cannot create 4x live targets: {error}");
        occluview_core::test_support::report_gpu_test_skip(
            "sculpt_tool_pipeline_is_compatible_with_a_multisampled_live_pass",
            &reason,
        );
        return;
    }

    let multisampled = crate::Renderer::with_shared_device_sample_count(
        device,
        queue,
        wgpu::TextureFormat::Rgba8Unorm,
        4,
    )
    .expect("a multisampled renderer");
    assert_eq!(multisampled.sample_count(), 4);
    draw_sculpt_into_a_live_shaped_pass(&multisampled);
}
