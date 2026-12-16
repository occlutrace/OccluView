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
mod tests {
    use std::time::Duration;

    use crate::offscreen::{Offscreen, RenderDeadline};

    use super::*;

    #[test]
    fn cpu_and_virtual_adapters_are_not_accepted_as_verified_hardware() {
        assert_eq!(
            adapter_result_for_device_type(wgpu::DeviceType::Cpu),
            AdapterResult::Fallback
        );
        assert_eq!(
            adapter_result_for_device_type(wgpu::DeviceType::VirtualGpu),
            AdapterResult::Fallback
        );
    }

    #[test]
    fn other_adapters_are_classified_as_fallback() {
        assert_eq!(
            adapter_result_for_device_type(wgpu::DeviceType::Other),
            AdapterResult::Fallback
        );
    }

    #[test]
    fn integrated_and_discrete_adapters_are_classified_as_hardware() {
        assert_eq!(
            adapter_result_for_device_type(wgpu::DeviceType::IntegratedGpu),
            AdapterResult::Hardware
        );
        assert_eq!(
            adapter_result_for_device_type(wgpu::DeviceType::DiscreteGpu),
            AdapterResult::Hardware
        );
    }

    #[test]
    fn fallback_policy_records_the_renderer_class_without_driver_metadata() {
        let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
        let result = pollster::block_on(Offscreen::new_with_adapter_policy(
            AdapterPolicy::FallbackOnly,
            RenderDeadline::after(Duration::from_secs(10)),
        ));
        let error = result.as_ref().err();
        assert!(
            error.is_none(),
            "the GPU test environment provides a fallback adapter: {error:?}"
        );
        let Some(offscreen) = result.ok() else { return };

        assert_eq!(offscreen.adapter_result(), AdapterResult::Fallback);
    }
}
