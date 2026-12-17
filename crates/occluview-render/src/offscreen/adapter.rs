//! Adapter selection policy and classification for headless rendering.
//! Integrated and discrete GPUs are hardware; CPU, virtual and other adapters are fallback.

/// Adapter-selection policy for a headless offscreen renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterPolicy {
    /// Hardware with a draw probe, falling back on failure.
    HardwareThenFallback,
    /// Software or virtual adapter only.
    FallbackOnly,
}

/// Adapter class a headless renderer ended up using.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterResult {
    /// Integrated or discrete GPU.
    Hardware,
    /// CPU, virtual or other adapter.
    Fallback,
}

pub(crate) const fn adapter_result_for_device_type(device_type: wgpu::DeviceType) -> AdapterResult {
    match device_type {
        wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu => AdapterResult::Hardware,
        wgpu::DeviceType::Other | wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Cpu => {
            AdapterResult::Fallback
        }
    }
}

#[cfg(test)]
mod tests;
