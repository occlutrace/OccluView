use std::time::Duration;

use crate::error::RenderError;

/// Adapter-selection policy for one headless offscreen renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterPolicy {
    /// Verified hardware with a probe, falling back if it cannot meet the deadline.
    HardwareThenFallback,
    /// Software or virtual adapter only, with no hardware probe.
    FallbackOnly,
}

/// Adapter class a headless renderer ended up using.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterResult {
    /// Integrated or discrete GPU.
    Hardware,
    /// CPU, virtual, or other adapter.
    Fallback,
}

/// Classify a device type; `Other` counts as a fallback adapter.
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
    use super::*;
    use crate::offscreen::{Offscreen, RenderDeadline};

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
    fn fallback_policy_records_the_renderer_class_without_driver_metadata() {
        let result = pollster::block_on(Offscreen::new_with_adapter_policy(
            AdapterPolicy::FallbackOnly,
            RenderDeadline::after(Duration::from_secs(5)),
        ));
        let error = result.as_ref().err();
        assert!(
            error.is_none(),
            "the GPU test environment provides a fallback adapter: {error:?}"
        );
        let Some(offscreen) = result.ok() else { return };

        assert_eq!(offscreen.adapter_result(), AdapterResult::Fallback);
    }

    #[test]
    fn unbounded_deadline_has_no_poll_timeout() {
        assert!(matches!(
            RenderDeadline::unbounded().poll_timeout(),
            Ok(None)
        ));
    }

    #[test]
    fn unrepresentable_render_timeout_is_refused_without_panicking() {
        let deadline = RenderDeadline::after(Duration::MAX);
        assert!(matches!(
            deadline.remaining(),
            Err(RenderError::ReadbackTimeout { timeout }) if timeout == Duration::MAX
        ));
        assert!(deadline.poll_timeout().is_err());
    }
}
