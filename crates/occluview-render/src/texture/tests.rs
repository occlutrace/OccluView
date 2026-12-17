#![allow(
    clippy::expect_used,
    reason = "texture tests assert box-filter output and fallback behavior"
)]

#[test]
fn an_oversized_texture_is_boxed_down_to_the_device_limit() {
    let mut rgba = Vec::new();
    for _ in 0..2 {
        for x in 0..4 {
            let value = if x < 2 { 40 } else { 200 };
            rgba.extend_from_slice(&[value, value, value, 255]);
        }
    }
    let texture = occluview_core::MeshTexture::new(4, 2, rgba);

    let fitted = super::fit_to_device(&texture, 2).expect("4 px is over a 2 px limit");
    assert_eq!((fitted.width, fitted.height), (2, 1));
    assert_eq!(fitted.rgba, vec![40, 40, 40, 255, 200, 200, 200, 255]);

    assert!(
        super::fit_to_device(&texture, 4).is_none(),
        "a texture that already fits is left alone"
    );
    assert!(
        super::fit_to_device(&texture, 8).is_none(),
        "and so is one well inside the limit"
    );
    assert!(
        super::fit_to_device(&texture, 0).is_none(),
        "a zero limit disables boxing"
    );
}

#[test]
fn boxing_down_fits_both_sides() {
    let texture = occluview_core::MeshTexture::new(9, 5, vec![128; 9 * 5 * 4]);
    let fitted = super::fit_to_device(&texture, 3).expect("9 px is over a 3 px limit");
    assert_eq!((fitted.width, fitted.height), (3, 2));
    assert_eq!(fitted.rgba, vec![128; 3 * 2 * 4]);
}

#[test]
fn boxing_down_averages_each_source_block() {
    let texture = occluview_core::MeshTexture::new(
        2,
        2,
        vec![
            0, 0, 0, 255, 100, 100, 100, 255, 200, 200, 200, 255, 255, 255, 255, 255,
        ],
    );
    let fitted = super::fit_to_device(&texture, 1).expect("2 px is over a 1 px limit");
    assert_eq!((fitted.width, fitted.height), (1, 1));
    assert_eq!(fitted.rgba, vec![138, 138, 138, 255]);
}

#[test]
fn boxing_down_averages_a_partial_edge_block_by_its_texel_count() {
    let texture = occluview_core::MeshTexture::new(
        3,
        2,
        vec![
            0, 0, 0, 255, 0, 0, 0, 255, 200, 200, 200, 255, 0, 0, 0, 255, 0, 0, 0, 255, 200, 200,
            200, 255,
        ],
    );
    let fitted = super::fit_to_device(&texture, 2).expect("3 px is over a 2 px limit");
    assert_eq!((fitted.width, fitted.height), (2, 1));
    assert_eq!(fitted.rgba, vec![0, 0, 0, 255, 200, 200, 200, 255]);
}

#[test]
fn an_oversized_texture_with_a_mismatched_buffer_is_not_boxed() {
    let texture = occluview_core::MeshTexture {
        width: u32::MAX,
        height: u32::MAX,
        rgba: Vec::new(),
    };
    assert!(super::fit_to_device(&texture, 2).is_none());
}

#[test]
fn a_zero_sized_mesh_texture_uploads_the_fallback_without_a_gpu_error() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");
    let texture = occluview_core::MeshTexture::new(0, 0, Vec::new());
    let gpu = super::GpuTexture::upload(&renderer, renderer.device(), renderer.queue(), &texture);
    assert_eq!(
        renderer.take_gpu_error(),
        None,
        "a zero-sized texture must not create a zero-sized GPU texture"
    );
    drop(gpu);
}

#[test]
fn an_upload_with_a_mismatched_pixel_buffer_uses_the_fallback() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");
    let texture = occluview_core::MeshTexture {
        width: 4,
        height: 4,
        rgba: Vec::new(),
    };
    let gpu = super::GpuTexture::upload(&renderer, renderer.device(), renderer.queue(), &texture);
    assert_eq!(
        renderer.take_gpu_error(),
        None,
        "a mismatched texture buffer must take the fallback without a GPU error"
    );
    drop(gpu);
}
