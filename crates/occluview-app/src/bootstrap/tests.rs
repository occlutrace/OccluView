//! Bootstrap tests for startup parsing, graphics preflight and crash handling.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Bootstrap tests expect fixed fixture setup and panic on unreachable states."
)]

use std::collections::VecDeque;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(windows))]
use std::time::Instant;

use eframe::egui_wgpu::wgpu;
#[cfg(target_os = "linux")]
use roxmltree::Document;

use super::crash::*;
#[cfg(target_os = "linux")]
use super::graphics::root_viewport_builder;
use super::graphics::{
    AdapterIdentity, GraphicsPreflight, LIVE_DEPTH_FORMAT, LIVE_SAFE_SAMPLE_COUNT,
    adapter_device_score, device_limits_for_backend, format_supports_live_render,
    live_msaa_override, live_sample_count_for, select_live_sample_count,
    validate_graphics_environment_values,
};
#[cfg(not(windows))]
use super::notice::*;
use super::*;

#[test]
fn preflight_candidates_fall_back_after_every_hardware_probe_fails() {
    let (working, failures) = graphics::probe_preflight_candidates(vec![0], vec![1], |candidate| {
        if candidate == 0 {
            Err(graphics::GraphicsProbeError::DeviceRequestFailed {
                adapter: "hardware".to_owned(),
                backend: wgpu::Backend::Vulkan,
                detail: "failed".to_owned(),
            })
        } else {
            Ok(candidate)
        }
    });
    assert_eq!(
        working,
        vec![1],
        "a usable software adapter must remain reachable"
    );
    assert_eq!(failures, vec!["hardware (Vulkan): failed"]);
}

#[test]
fn graphics_probe_errors_keep_the_existing_message_text() {
    let no_adapter = graphics::GraphicsProbeError::NoPresentableAdapter;
    assert_eq!(
        no_adapter.to_string(),
        "no graphics adapter can present to the desktop surface; run `occluview --diagnostics` and check the GPU driver, or set OCCLUVIEW_LIVE_MSAA=1 to start without multisampling"
    );
    let device_failed = graphics::GraphicsProbeError::DeviceRequestFailed {
        adapter: "hardware".to_owned(),
        backend: wgpu::Backend::Gl,
        detail: "device lost".to_owned(),
    };
    assert_eq!(device_failed.to_string(), "hardware (Gl): device lost");
}

#[test]
fn preflight_candidates_skip_software_when_hardware_is_usable() {
    let mut probed = Vec::new();
    let (working, failures) =
        graphics::probe_preflight_candidates(vec![0, 1], vec![2], |candidate| {
            probed.push(candidate);
            Ok(candidate)
        });
    assert_eq!(working, vec![0, 1]);
    assert_eq!(
        probed,
        vec![0, 1],
        "healthy hardware must avoid software worker startup"
    );
    assert!(failures.is_empty());
}

#[test]
fn preflight_candidates_handle_software_only_and_empty_lists() {
    let (working, failures) = graphics::probe_preflight_candidates(Vec::<u8>::new(), vec![1], Ok);
    assert_eq!(working, vec![1]);
    assert!(failures.is_empty());
    let (working, failures) =
        graphics::probe_preflight_candidates(Vec::<u8>::new(), Vec::new(), Ok);
    assert!(working.is_empty());
    assert!(failures.is_empty());
}

#[test]
fn native_options_use_the_low_latency_surface_contract() {
    let options = native_options(&GraphicsPreflight::default(), "Fenêtre localisée");

    assert_eq!(
        options.wgpu_options.surface,
        eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY
    );
    assert_eq!(
        options.viewport.title.as_deref(),
        Some("Fenêtre localisée"),
        "the first window frame must use the localized window title"
    );
    let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = options.wgpu_options.wgpu_setup else {
        panic!("OccluView must create its own wgpu setup");
    };
    assert!(
        setup.native_adapter_selector.is_some(),
        "startup must reject adapters that cannot present to the desktop surface"
    );
}

#[test]
fn graphics_limits_never_exceed_a_weak_adapter() {
    let supported = wgpu::Limits {
        max_texture_dimension_2d: 4096,
        ..wgpu::Limits::default()
    };

    let requested = device_limits_for_backend(wgpu::Backend::Gl, &supported);

    assert_eq!(requested.max_texture_dimension_2d, 4096);
}

#[test]
fn graphics_limits_keep_the_requested_budget_when_hardware_supports_it() {
    let supported = wgpu::Limits {
        max_texture_dimension_2d: 16_384,
        ..wgpu::Limits::default()
    };

    let requested = device_limits_for_backend(wgpu::Backend::Vulkan, &supported);

    assert_eq!(requested.max_texture_dimension_2d, 8192);
}

fn format_features(
    allowed_usages: wgpu::TextureUsages,
    flags: wgpu::TextureFormatFeatureFlags,
) -> wgpu::TextureFormatFeatures {
    wgpu::TextureFormatFeatures {
        allowed_usages,
        flags,
    }
}

#[test]
fn live_render_contract_rejects_a_sampleable_only_depth_format() {
    let sampleable_only = format_features(
        wgpu::TextureUsages::TEXTURE_BINDING,
        wgpu::TextureFormatFeatureFlags::empty(),
    );

    assert!(
        !format_supports_live_render(sampleable_only, LIVE_SAFE_SAMPLE_COUNT, false,),
        "sample count one is not enough when the format cannot be a render attachment"
    );
}

#[test]
fn live_render_contract_requires_blending_for_translucent_pipelines() {
    let renderable_but_not_blendable = format_features(
        wgpu::TextureUsages::RENDER_ATTACHMENT,
        wgpu::TextureFormatFeatureFlags::empty(),
    );

    assert!(
        !format_supports_live_render(renderable_but_not_blendable, LIVE_SAFE_SAMPLE_COUNT, true,),
        "the live target is used by transparent and sculpt pipelines"
    );
    assert!(format_supports_live_render(
        renderable_but_not_blendable,
        LIVE_SAFE_SAMPLE_COUNT,
        false,
    ));
}

#[test]
fn an_unknown_backend_override_is_detectably_empty() {
    assert!(wgpu::Backends::from_comma_list("not-a-backend").is_empty());
    assert!(!wgpu::Backends::from_comma_list("vulkan,gl").is_empty());
}

#[test]
fn graphics_environment_validation_rejects_empty_or_unknown_values() {
    assert!(validate_graphics_environment_values(Some(std::ffi::OsStr::new("")), None,).is_err());
    assert!(
        validate_graphics_environment_values(
            Some(std::ffi::OsStr::new("vulkan")),
            Some(std::ffi::OsStr::new("turbo")),
        )
        .is_err()
    );
}

#[test]
fn graphics_environment_validation_accepts_wgpu_spellings() {
    assert!(
        validate_graphics_environment_values(
            Some(std::ffi::OsStr::new("vk, gl")),
            Some(std::ffi::OsStr::new("HIGH")),
        )
        .is_ok()
    );
    assert!(
        validate_graphics_environment_values(None, Some(std::ffi::OsStr::new("none")),).is_ok()
    );
}

#[test]
fn diagnostics_keeps_an_invalid_environment_error_in_the_report() {
    let details = graphics_diagnostics_details(Err(anyhow::anyhow!("invalid backend")));

    assert!(details.contains("status: invalid_environment"));
    assert!(details.contains("error: invalid backend"));
}

#[test]
fn diagnostics_fails_when_no_report_path_was_created() {
    assert!(require_report_path(None).is_err());
    let path = PathBuf::from("/tmp/occluview-diagnostics.txt");
    assert_eq!(
        require_report_path(Some(path.clone())).expect("a present report path is valid"),
        path
    );
}

#[test]
fn startup_journal_paths_fall_back_without_duplicate_entries() {
    let fallback = PathBuf::from("/tmp/occluview-startup-journal.log");
    assert_eq!(
        startup_journal_paths_from(None, fallback.clone()),
        vec![fallback.clone()]
    );
    assert_eq!(
        startup_journal_paths_from(Some(fallback.clone()), fallback.clone()),
        vec![fallback.clone()]
    );
    assert_eq!(
        startup_journal_paths_from(
            Some(PathBuf::from("/state/startup-journal.log")),
            fallback.clone(),
        ),
        vec![PathBuf::from("/state/startup-journal.log"), fallback,]
    );
}

#[cfg(unix)]
#[test]
fn startup_journal_refuses_a_symlinked_log_path() {
    use std::os::unix::fs::symlink;

    let directory =
        std::env::temp_dir().join(format!("occluview-journal-symlink-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&directory));
    std::fs::create_dir_all(&directory).expect("a unique temp directory is creatable");
    let canary = directory.join("canary");
    let journal = directory.join("journal.log");
    std::fs::write(&canary, "unchanged").expect("the canary is writable");
    symlink(&canary, &journal).expect("a symlink can be planted at the journal path");

    assert!(append_journal_line(&journal, "stage=entry").is_err());
    assert_eq!(
        std::fs::read_to_string(&canary).expect("the canary stays readable"),
        "unchanged"
    );

    std::fs::remove_file(&journal).expect("the symlink is removable");
    append_journal_line(&journal, "stage=entry").expect("a regular journal path is writable");
    let contents = std::fs::read_to_string(&journal).expect("the journal is readable");
    assert!(contents.contains("stage=entry"));

    drop(std::fs::remove_dir_all(&directory));
}

#[test]
fn adapter_ranking_respects_the_requested_power_profile() {
    assert!(
        adapter_device_score(
            wgpu::DeviceType::IntegratedGpu,
            wgpu::PowerPreference::LowPower
        ) > adapter_device_score(
            wgpu::DeviceType::IntegratedGpu,
            wgpu::PowerPreference::HighPerformance
        )
    );
    assert!(
        adapter_device_score(
            wgpu::DeviceType::DiscreteGpu,
            wgpu::PowerPreference::HighPerformance
        ) > adapter_device_score(
            wgpu::DeviceType::DiscreteGpu,
            wgpu::PowerPreference::LowPower
        )
    );
}

#[test]
fn live_sample_policy_uses_msaa_when_the_selected_adapter_supports_it() {
    assert_eq!(select_live_sample_count(true), 4);
    assert_eq!(select_live_sample_count(false), 1);
}

fn adapter_identity(device_type: wgpu::DeviceType, supports_live_msaa_4: bool) -> AdapterIdentity {
    AdapterIdentity {
        name: format!("fixture-{device_type:?}"),
        vendor: 0,
        device: 0,
        device_type,
        device_pci_bus_id: String::new(),
        backend: wgpu::Backend::Vulkan,
        supports_live_msaa_4,
    }
}

#[test]
fn live_sample_count_is_safe_across_all_preflight_candidates() {
    let power = wgpu::PowerPreference::HighPerformance;
    let integrated_without = adapter_identity(wgpu::DeviceType::IntegratedGpu, false);
    let discrete_with = adapter_identity(wgpu::DeviceType::DiscreteGpu, true);
    let integrated_with = adapter_identity(wgpu::DeviceType::IntegratedGpu, true);
    let discrete_without = adapter_identity(wgpu::DeviceType::DiscreteGpu, false);

    assert_eq!(
        live_sample_count_for(&[integrated_without.clone(), discrete_with], power, None),
        1,
        "a lower-scoring 1x-only adapter can become the presentable one"
    );
    assert_eq!(
        live_sample_count_for(&[integrated_with, discrete_without], power, None),
        1,
        "a hybrid set with any 1x-only candidate must stay launchable"
    );
    assert_eq!(
        live_sample_count_for(
            &[
                integrated_without,
                adapter_identity(wgpu::DeviceType::DiscreteGpu, false)
            ],
            power,
            None,
        ),
        1,
        "no capable candidate must use the safe profile"
    );
    assert_eq!(
        live_sample_count_for(
            &[
                adapter_identity(wgpu::DeviceType::IntegratedGpu, true),
                adapter_identity(wgpu::DeviceType::DiscreteGpu, true),
            ],
            power,
            None,
        ),
        4,
        "4x stays enabled when every candidate proved the profile"
    );
    assert_eq!(
        live_sample_count_for(&[], power, None),
        1,
        "no adapter at all must not ask for multisampled targets"
    );
}

#[test]
fn live_sample_count_keeps_the_selector_first_tie() {
    let first = adapter_identity(wgpu::DeviceType::IntegratedGpu, false);
    let second = adapter_identity(wgpu::DeviceType::IntegratedGpu, true);

    assert_eq!(
        live_sample_count_for(
            &[first, second],
            wgpu::PowerPreference::HighPerformance,
            None,
        ),
        1,
        "a later capable adapter cannot make an earlier 1x-only candidate fail"
    );
}

#[test]
fn the_msaa_environment_override_wins_over_adapter_capability() {
    assert_eq!(live_msaa_override(Some("1")), Some(1));
    assert_eq!(live_msaa_override(Some(" off ")), Some(1));
    assert_eq!(live_msaa_override(Some("false")), Some(1));
    assert_eq!(live_msaa_override(Some("4")), Some(4));
    assert_eq!(live_msaa_override(Some("yes")), None, "a typo stays safe");
    assert_eq!(live_msaa_override(None), None);

    let capable = adapter_identity(wgpu::DeviceType::DiscreteGpu, true);
    assert_eq!(
        live_sample_count_for(
            std::slice::from_ref(&capable),
            wgpu::PowerPreference::HighPerformance,
            live_msaa_override(Some("1"))
        ),
        1,
        "the override must turn multisampling off on capable hardware"
    );
    let capable_but_unsupported = adapter_identity(wgpu::DeviceType::DiscreteGpu, false);
    assert_eq!(
        live_sample_count_for(
            std::slice::from_ref(&capable_but_unsupported),
            wgpu::PowerPreference::HighPerformance,
            live_msaa_override(Some("4"))
        ),
        4,
        "the override must be able to force the multisampled profile back on"
    );
}

#[test]
fn the_live_window_options_match_the_render_contract() {
    let preflight = GraphicsPreflight {
        adapters: Vec::new(),
        live_sample_count: 4,
        shared_setup: None,
    };
    let options = native_options(&preflight, "OccluView 3D Viewer");

    assert_eq!(
        options.multisampling, preflight.live_sample_count,
        "eframe's pass and the custom viewport must use one sample count"
    );
    assert_eq!(
        eframe::egui_wgpu::depth_format_from_bits(options.depth_buffer, options.stencil_buffer),
        Some(LIVE_DEPTH_FORMAT),
        "the pipelines declare LIVE_DEPTH_FORMAT, so the window must ask eframe for that pass"
    );
}

#[test]
fn device_reuse_requires_one_unambiguous_native_gpu() {
    let vulkan = AdapterIdentity {
        name: "native GPU".to_string(),
        vendor: 0x10de,
        device: 0x1c82,
        device_type: wgpu::DeviceType::DiscreteGpu,
        device_pci_bus_id: "0000:29:00.0".to_string(),
        backend: wgpu::Backend::Vulkan,
        supports_live_msaa_4: true,
    };
    let mut dx12 = vulkan.clone();
    dx12.backend = wgpu::Backend::Dx12;
    let reusable = graphics::can_reuse_preflight_devices;
    assert!(reusable(&[vulkan.clone(), dx12.clone()]));
    dx12.device_pci_bus_id = "0000:30:00.0".to_string();
    assert!(
        !reusable(&[vulkan.clone(), dx12.clone()]),
        "a second card retains surface selection"
    );
    dx12.device_pci_bus_id.clear();
    assert!(
        !reusable(&[vulkan.clone(), dx12]),
        "missing physical identity is ambiguous"
    );
    assert!(
        !reusable(&[vulkan.clone(), vulkan]),
        "duplicate backend entries retain surface selection"
    );
}

#[test]
fn the_device_request_takes_its_buffer_ceiling_from_the_adapter() {
    let generous = wgpu::Limits {
        max_buffer_size: 3 * 1024 * 1024 * 1024,
        ..wgpu::Limits::default()
    };
    let requested = device_limits_for_backend(wgpu::Backend::Vulkan, &generous);
    assert_eq!(
        requested.max_buffer_size, generous.max_buffer_size,
        "the request must not lower an adapter that offers more than the default tier"
    );

    let modest = wgpu::Limits {
        max_buffer_size: 64 * 1024 * 1024,
        ..wgpu::Limits::default()
    };
    let requested = device_limits_for_backend(wgpu::Backend::Gl, &modest);
    assert_eq!(
        requested.max_buffer_size,
        64 * 1024 * 1024,
        "and a device request may never exceed what a weak adapter reports"
    );
}

mod platform;
