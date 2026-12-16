//! Headless renderer construction over wgpu primary backends with optional fallback enforcement.
//! Fails with `NoAdapter` without a matching adapter and maps device setup errors to `Surface`.

use crate::error::RenderError;
use crate::offscreen::{AdapterResult, adapter_result_for_device_type};

use super::Renderer;

impl Renderer {
    /// Create a headless renderer on the forced fallback adapter.
    ///
    /// # Errors
    /// [`RenderError::NoAdapter`] without a fallback adapter,
    /// [`RenderError::Surface`] if setup fails.
    pub async fn new_headless(target_format: wgpu::TextureFormat) -> Result<Self, RenderError> {
        Self::new_headless_with(target_format, true, None).await
    }

    pub(crate) async fn new_headless_on_adapter(
        target_format: wgpu::TextureFormat,
        expected: AdapterResult,
    ) -> Result<Self, RenderError> {
        let force_fallback_adapter = matches!(expected, AdapterResult::Fallback);
        Self::new_headless_with(target_format, force_fallback_adapter, Some(expected)).await
    }

    async fn new_headless_with(
        target_format: wgpu::TextureFormat,
        force_fallback_adapter: bool,
        expected: Option<AdapterResult>,
    ) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            // GL probes EGL even without a display and can crash the NVIDIA driver at process exit.
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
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
        let adapter_result = adapter_result_for_device_type(adapter.get_info().device_type);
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
}
