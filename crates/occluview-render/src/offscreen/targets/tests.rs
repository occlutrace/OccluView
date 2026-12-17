use super::*;

#[test]
fn render_extent_validation_rejects_empty_oversized_and_unreadable_targets() {
    let limits = wgpu::Limits::downlevel_defaults();
    assert!(validate_render_extent(&limits, 1, 1).is_ok());
    assert!(matches!(
        validate_render_extent(&limits, 0, 1),
        Err(RenderError::Surface(_))
    ));
    assert!(matches!(
        validate_render_extent(&limits, 1, 0),
        Err(RenderError::Surface(_))
    ));
    assert!(matches!(
        validate_render_extent(&limits, limits.max_texture_dimension_2d + 1, 1),
        Err(RenderError::Surface(_))
    ));
    let tiny_budget = wgpu::Limits {
        max_buffer_size: 1024,
        ..wgpu::Limits::downlevel_defaults()
    };
    assert!(validate_render_extent(&tiny_budget, 64, 2).is_ok());
    assert!(matches!(
        validate_render_extent(&tiny_budget, 64, 8),
        Err(RenderError::Surface(_))
    ));
    let huge = wgpu::Limits {
        max_texture_dimension_2d: u32::MAX,
        max_buffer_size: u64::MAX,
        ..wgpu::Limits::downlevel_defaults()
    };
    assert!(matches!(
        validate_render_extent(&huge, u32::MAX, 1),
        Err(RenderError::Surface(_))
    ));
}
