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
    let offscreen = match result {
        Ok(offscreen) => offscreen,
        Err(crate::RenderError::NoAdapter) => {
            occluview_core::test_support::report_gpu_test_skip(
                "fallback_policy_records_the_renderer_class_without_driver_metadata",
                "no GPU adapter",
            );
            return;
        }
        Err(error) => panic!("fallback renderer initialization failed: {error:?}"),
    };
    assert_eq!(offscreen.adapter_result(), AdapterResult::Fallback);
}
