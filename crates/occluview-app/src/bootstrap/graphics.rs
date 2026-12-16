//! Graphics device preflight and live multisampling selection.

use std::sync::Arc;

use anyhow::Result;
use eframe::egui;
use eframe::egui_wgpu::wgpu;
use thiserror::Error;

use crate::ui::format::push_line;

use super::{MAX_RENDER_TEXTURE_DIMENSION, load_window_icon};

const LIVE_MSAA_SAMPLE_COUNT: u16 = 4;

/// Window depth and stencil buffer widths requested from eframe.
const DEPTH_BUFFER_BITS: u8 = 24;
const STENCIL_BUFFER_BITS: u8 = 8;
/// Default root window size before the persisted size is applied, in points.
const DEFAULT_WINDOW_SIZE: [f32; 2] = [1024.0, 768.0];
/// Adapter ranking scores for each device class.
const DISCRETE_GPU_SCORE: i32 = 40;
const INTEGRATED_GPU_SCORE: i32 = 30;
const VIRTUAL_GPU_SCORE: i32 = 20;
const CPU_GPU_SCORE: i32 = 10;
const PREFERENCE_BONUS: i32 = 5;

pub(super) const LIVE_SAFE_SAMPLE_COUNT: u16 = 1;

/// Depth/stencil format the live-pass pipelines declare, shared with the render crate.
pub(super) const LIVE_DEPTH_FORMAT: wgpu::TextureFormat = occluview_render::live_depth_format();

const LIVE_SURFACE_FORMATS: [wgpu::TextureFormat; 4] = [
    wgpu::TextureFormat::Rgba8Unorm,
    wgpu::TextureFormat::Bgra8Unorm,
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Bgra8UnormSrgb,
];

#[derive(Clone, Debug)]
pub(super) struct GraphicsPreflight {
    pub(super) adapters: Vec<AdapterIdentity>,
    pub(super) live_sample_count: u16,
    pub(super) shared_setup: Option<eframe::egui_wgpu::WgpuSetup>,
}

impl Default for GraphicsPreflight {
    fn default() -> Self {
        Self {
            adapters: Vec::new(),
            live_sample_count: LIVE_SAFE_SAMPLE_COUNT,
            shared_setup: None,
        }
    }
}

pub(super) fn native_options(
    preflight: &GraphicsPreflight,
    window_title: &str,
) -> eframe::NativeOptions {
    let mut wgpu_setup = preflight
        .shared_setup
        .clone()
        .unwrap_or_else(eframe::egui_wgpu::WgpuSetup::without_display_handle);
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(create_new) = &mut wgpu_setup {
        create_new.device_descriptor = Arc::new(device_descriptor_for_adapter);
        let power_preference = create_new.power_preference;
        let preflight = preflight.clone();
        create_new.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
            select_native_adapter(adapters, surface, power_preference, &preflight)
                .map_err(|error| error.to_string())
        }));
    }

    eframe::NativeOptions {
        viewport: root_viewport_builder(window_title),
        renderer: eframe::Renderer::Wgpu,
        depth_buffer: DEPTH_BUFFER_BITS,
        stencil_buffer: STENCIL_BUFFER_BITS,
        multisampling: preflight.live_sample_count,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            surface: eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY,
            wgpu_setup,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn native_graphics_profile() -> (wgpu::InstanceDescriptor, wgpu::PowerPreference) {
    let eframe::egui_wgpu::WgpuSetup::CreateNew(create_new) =
        eframe::egui_wgpu::WgpuSetup::without_display_handle()
    else {
        unreachable!("native graphics setup must create its own wgpu instance");
    };
    (create_new.instance_descriptor, create_new.power_preference)
}

/// Why graphics adapter selection or a preflight probe failed.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub(super) enum GraphicsProbeError {
    /// No adapter can present to the desktop surface.
    #[error(
        "no graphics adapter can present to the desktop surface; run `occluview --diagnostics` and check the GPU driver, or set OCCLUVIEW_LIVE_MSAA=1 to start without multisampling"
    )]
    NoPresentableAdapter,
    /// Requesting a device from an adapter failed during preflight.
    #[error("{adapter} ({backend:?}): {detail}")]
    DeviceRequestFailed {
        /// Adapter name reported by wgpu.
        adapter: String,
        /// Backend the adapter belongs to.
        backend: wgpu::Backend,
        /// Driver error text.
        detail: String,
    },
}

/// Best adapter that can present to the desktop surface, ranked by power preference.
fn adapter_surface_has_formats(
    adapter: &wgpu::Adapter,
    surface: Option<&wgpu::Surface<'_>>,
) -> bool {
    surface.is_none_or(|surface| !surface.get_capabilities(adapter).formats.is_empty())
}

fn adapter_matches_preflight(info: &wgpu::AdapterInfo, preflight: &GraphicsPreflight) -> bool {
    preflight.adapters.is_empty()
        || preflight
            .adapters
            .iter()
            .any(|candidate| candidate.matches(info))
}

fn log_adapter_without_surface_format(info: &wgpu::AdapterInfo) {
    tracing::debug!(
        adapter = %info.name,
        backend = ?info.backend,
        "skipping adapter without a surface format"
    );
}

fn log_adapter_failed_preflight(info: &wgpu::AdapterInfo) {
    tracing::debug!(
        adapter = %info.name,
        backend = ?info.backend,
        "skipping adapter that failed graphics preflight"
    );
}

fn log_adapter_unsupported_live_targets(info: &wgpu::AdapterInfo, sample_count: u16) {
    tracing::warn!(
        adapter = %info.name,
        backend = ?info.backend,
        sample_count,
        "skipping adapter that cannot create the configured live targets; \
         set {LIVE_MSAA_ENV}=1 to start without multisampling"
    );
}

fn adapter_passes_preflight(
    adapter: &wgpu::Adapter,
    info: &wgpu::AdapterInfo,
    surface: Option<&wgpu::Surface<'_>>,
    preflight: &GraphicsPreflight,
) -> bool {
    if !adapter_surface_has_formats(adapter, surface) {
        log_adapter_without_surface_format(info);
        return false;
    }
    if !adapter_matches_preflight(info, preflight) {
        log_adapter_failed_preflight(info);
        return false;
    }
    if !adapter_supports_live_sample_count(adapter, surface, preflight.live_sample_count) {
        log_adapter_unsupported_live_targets(info, preflight.live_sample_count);
        return false;
    }
    true
}

fn select_native_adapter(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
    power_preference: wgpu::PowerPreference,
    preflight: &GraphicsPreflight,
) -> Result<wgpu::Adapter, GraphicsProbeError> {
    let mut best: Option<(i32, usize)> = None;
    for (index, adapter) in adapters.iter().enumerate() {
        let info = adapter.get_info();
        if !adapter_passes_preflight(adapter, &info, surface, preflight) {
            continue;
        }
        let score = adapter_device_score(info.device_type, power_preference);
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, index));
        }
    }

    let Some((_, index)) = best else {
        return Err(GraphicsProbeError::NoPresentableAdapter);
    };
    let adapter = adapters[index].clone();
    let info = adapter.get_info();
    tracing::info!(
        adapter = %info.name,
        backend = ?info.backend,
        device_type = ?info.device_type,
        "surface-compatible wgpu adapter selected"
    );
    Ok(adapter)
}

/// Whether the adapter can build the live targets in this surface's formats.
fn adapter_supports_live_sample_count(
    adapter: &wgpu::Adapter,
    surface: Option<&wgpu::Surface<'_>>,
    sample_count: u16,
) -> bool {
    let color_format = surface
        .map(|surface| surface.get_capabilities(adapter).formats)
        .map_or_else(
            || Some(wgpu::TextureFormat::Rgba8Unorm),
            |formats| eframe::egui_wgpu::preferred_framebuffer_format(&formats).ok(),
        );
    color_format.is_some_and(|format| {
        format_supports_live_render(
            adapter.get_texture_format_features(format),
            sample_count,
            true,
        ) && format_supports_live_render(
            adapter.get_texture_format_features(LIVE_DEPTH_FORMAT),
            sample_count,
            false,
        )
    })
}

/// Whether the format meets the live pass contract: attachment, blending, sample count.
pub(super) fn format_supports_live_render(
    features: wgpu::TextureFormatFeatures,
    sample_count: u16,
    requires_blending: bool,
) -> bool {
    features
        .allowed_usages
        .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        && (!requires_blending
            || features
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::BLENDABLE))
        && features
            .flags
            .sample_count_supported(u32::from(sample_count))
}

pub(super) fn adapter_device_score(
    device_type: wgpu::DeviceType,
    power_preference: wgpu::PowerPreference,
) -> i32 {
    let base = match device_type {
        wgpu::DeviceType::DiscreteGpu => DISCRETE_GPU_SCORE,
        wgpu::DeviceType::IntegratedGpu => INTEGRATED_GPU_SCORE,
        wgpu::DeviceType::VirtualGpu => VIRTUAL_GPU_SCORE,
        wgpu::DeviceType::Cpu => CPU_GPU_SCORE,
        wgpu::DeviceType::Other => 0,
    };
    match power_preference {
        wgpu::PowerPreference::LowPower if device_type == wgpu::DeviceType::IntegratedGpu => {
            base + PREFERENCE_BONUS
        }
        wgpu::PowerPreference::HighPerformance if device_type == wgpu::DeviceType::DiscreteGpu => {
            base + PREFERENCE_BONUS
        }
        _ => base,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct AdapterIdentity {
    pub(super) name: String,
    pub(super) vendor: u32,
    pub(super) device: u32,
    pub(super) device_type: wgpu::DeviceType,
    pub(super) device_pci_bus_id: String,
    pub(super) backend: wgpu::Backend,
    pub(super) supports_live_msaa_4: bool,
}

impl AdapterIdentity {
    fn from_adapter(adapter: &wgpu::Adapter) -> Self {
        let info = adapter.get_info();
        Self {
            name: info.name.clone(),
            vendor: info.vendor,
            device: info.device,
            device_type: info.device_type,
            device_pci_bus_id: info.device_pci_bus_id.clone(),
            backend: info.backend,
            supports_live_msaa_4: adapter_supports_preflight_msaa_4(adapter),
        }
    }

    fn matches(&self, info: &wgpu::AdapterInfo) -> bool {
        self.name == info.name
            && self.vendor == info.vendor
            && self.device == info.device
            && self.device_type == info.device_type
            && self.device_pci_bus_id == info.device_pci_bus_id
            && self.backend == info.backend
    }
}

fn adapter_supports_preflight_msaa_4(adapter: &wgpu::Adapter) -> bool {
    format_supports_live_render(
        adapter.get_texture_format_features(LIVE_DEPTH_FORMAT),
        LIVE_MSAA_SAMPLE_COUNT,
        false,
    ) && LIVE_SURFACE_FORMATS.iter().all(|&format| {
        format_supports_live_render(
            adapter.get_texture_format_features(format),
            LIVE_MSAA_SAMPLE_COUNT,
            true,
        )
    })
}

pub(super) fn select_live_sample_count(selected_adapter_supports_msaa_4: bool) -> u16 {
    if selected_adapter_supports_msaa_4 {
        LIVE_MSAA_SAMPLE_COUNT
    } else {
        LIVE_SAFE_SAMPLE_COUNT
    }
}

/// Environment switch for live multisampling: `1`, `off`, or `false` selects
/// single-sample; `4` selects multisampled.
const LIVE_MSAA_ENV: &str = "OCCLUVIEW_LIVE_MSAA";

pub(super) fn live_msaa_override(value: Option<&str>) -> Option<u16> {
    match value.map(str::trim) {
        Some("1" | "off" | "false") => Some(LIVE_SAFE_SAMPLE_COUNT),
        Some("4") => Some(LIVE_MSAA_SAMPLE_COUNT),
        _ => None,
    }
}

/// Sample count for preflighted adapters; an override wins and 4x needs every candidate.
pub(super) fn live_sample_count_for(
    adapters: &[AdapterIdentity],
    _power_preference: wgpu::PowerPreference,
    override_count: Option<u16>,
) -> u16 {
    if let Some(count) = override_count {
        return count;
    }
    // The selector may reject a higher-scoring adapter, so every candidate must support 4x.
    let every_candidate_supports_msaa_4 =
        !adapters.is_empty() && adapters.iter().all(|adapter| adapter.supports_live_msaa_4);
    select_live_sample_count(every_candidate_supports_msaa_4)
}

pub(super) fn validate_graphics_environment() -> Result<()> {
    let raw_backends = std::env::var_os("WGPU_BACKEND");
    let raw_power_preference = std::env::var_os("WGPU_POWER_PREF");
    validate_graphics_environment_values(raw_backends.as_deref(), raw_power_preference.as_deref())
}

pub(super) fn validate_graphics_environment_values(
    raw_backends: Option<&std::ffi::OsStr>,
    raw_power_preference: Option<&std::ffi::OsStr>,
) -> Result<()> {
    if let Some(raw_backends) = raw_backends {
        let raw_backends = raw_backends.to_string_lossy();
        if wgpu::Backends::from_comma_list(&raw_backends).is_empty() {
            return Err(anyhow::anyhow!(
                "WGPU_BACKEND={raw_backends:?} selects no known graphics backend; unset it or use vulkan, dx12, metal, or gl"
            ));
        }
    }
    if let Some(raw_power_preference) = raw_power_preference {
        let raw_power_preference = raw_power_preference.to_string_lossy();
        if !matches!(
            raw_power_preference.to_ascii_lowercase().as_str(),
            "low" | "high" | "none"
        ) {
            return Err(anyhow::anyhow!(
                "WGPU_POWER_PREF={raw_power_preference:?} is invalid; unset it or use low, high, or none"
            ));
        }
    }
    Ok(())
}

type ProbeOutcome = (AdapterIdentity, wgpu::Adapter, wgpu::Device, wgpu::Queue);

fn enumerate_ranked_adapters(
    instance: &wgpu::Instance,
    backends: wgpu::Backends,
    power_preference: wgpu::PowerPreference,
) -> Vec<wgpu::Adapter> {
    let mut adapters = pollster::block_on(instance.enumerate_adapters(backends));
    adapters.sort_by(|left, right| {
        let left_info = left.get_info();
        let right_info = right.get_info();
        adapter_device_score(right_info.device_type, power_preference).cmp(&adapter_device_score(
            left_info.device_type,
            power_preference,
        ))
    });
    adapters
}

fn probe_graphics_adapter(
    adapter: wgpu::Adapter,
    power_preference: wgpu::PowerPreference,
) -> Result<ProbeOutcome, GraphicsProbeError> {
    let info = adapter.get_info();
    match pollster::block_on(adapter.request_device(&device_descriptor_for_adapter(&adapter))) {
        Ok((device, queue)) => {
            tracing::info!(
                adapter = %info.name,
                backend = ?info.backend,
                device_type = ?info.device_type,
                power_preference = ?power_preference,
                "graphics device preflight passed"
            );
            Ok((
                AdapterIdentity::from_adapter(&adapter),
                adapter,
                device,
                queue,
            ))
        }
        Err(error) => Err(GraphicsProbeError::DeviceRequestFailed {
            adapter: info.name,
            backend: info.backend,
            detail: error.to_string(),
        }),
    }
}

fn shared_preflight_setup(
    instance: &wgpu::Instance,
    identities: &[AdapterIdentity],
    working_adapters: &[ProbeOutcome],
    live_sample_count: u16,
) -> Option<eframe::egui_wgpu::WgpuSetup> {
    if !can_reuse_preflight_devices(identities) {
        return None;
    }
    let (_, adapter, device, queue) = &working_adapters[0];
    let info = adapter.get_info();
    let reusable = matches!(
        info.device_type,
        wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
    ) && info.backend != wgpu::Backend::Gl
        && adapter_supports_live_sample_count(adapter, None, live_sample_count);
    reusable.then(|| {
        eframe::egui_wgpu::WgpuSetup::Existing(eframe::egui_wgpu::WgpuSetupExisting {
            instance: instance.clone(),
            adapter: adapter.clone(),
            device: device.clone(),
            queue: queue.clone(),
        })
    })
}

/// Request a device before the window exists, trying every hardware adapter
/// before falling back to software adapters.
pub(super) fn preflight_graphics_devices() -> Result<GraphicsPreflight> {
    let (descriptor, power_preference) = native_graphics_profile();
    let backends = descriptor.backends;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = enumerate_ranked_adapters(&instance, backends, power_preference);
    if adapters.is_empty() {
        return Err(anyhow::anyhow!(
            "no graphics adapter was found for the selected backend; run `occluview --diagnostics` and install or update the GPU driver"
        ));
    }
    let (hardware, software): (Vec<_>, Vec<_>) = adapters
        .into_iter()
        .partition(|adapter| adapter.get_info().device_type != wgpu::DeviceType::Cpu);
    let (native, gl): (Vec<_>, Vec<_>) = hardware
        .into_iter()
        .partition(|adapter| adapter.get_info().backend != wgpu::Backend::Gl);
    let mut probe = |adapter: wgpu::Adapter| probe_graphics_adapter(adapter, power_preference);
    let (mut working_adapters, mut failures) = probe_preflight_candidates(native, gl, &mut probe);
    if working_adapters.is_empty() {
        let (working, failed) = probe_preflight_candidates(Vec::new(), software, &mut probe);
        working_adapters = working;
        failures.extend(failed);
    }
    if working_adapters.is_empty() {
        return Err(anyhow::anyhow!(
            "no graphics adapter could create a device; run `occluview --diagnostics`; \
             attempts: {}",
            failures.join("; ")
        ));
    }
    if !failures.is_empty() {
        tracing::warn!(
            failed_adapters = ?failures,
            "some graphics adapters failed preflight; \
             restricting surface selection to working adapters"
        );
    }
    let identities: Vec<_> = working_adapters
        .iter()
        .map(|candidate| candidate.0.clone())
        .collect();
    let live_sample_count = live_sample_count_for(
        &identities,
        power_preference,
        live_msaa_override(std::env::var(LIVE_MSAA_ENV).ok().as_deref()),
    );
    tracing::info!(
        sample_count = live_sample_count,
        override_env = %LIVE_MSAA_ENV,
        "live viewport sample count selected"
    );
    let shared_setup =
        shared_preflight_setup(&instance, &identities, &working_adapters, live_sample_count);
    Ok(GraphicsPreflight {
        adapters: identities,
        live_sample_count,
        shared_setup,
    })
}

/// Whether the adapters are one PCI device; a single adapter is reused without a PCI id.
pub(super) fn can_reuse_preflight_devices(adapters: &[AdapterIdentity]) -> bool {
    let Some(first) = adapters.first() else {
        return false;
    };
    if adapters.len() == 1 {
        return true;
    }
    !first.device_pci_bus_id.is_empty()
        && adapters.iter().enumerate().all(|(index, candidate)| {
            candidate.vendor == first.vendor
                && candidate.device == first.device
                && candidate.device_type == first.device_type
                && candidate.device_pci_bus_id == first.device_pci_bus_id
                && adapters[..index]
                    .iter()
                    .all(|previous| previous.backend != candidate.backend)
        })
}

pub(super) fn probe_preflight_candidates<T, U>(
    hardware: Vec<T>,
    software: Vec<T>,
    mut probe: impl FnMut(T) -> Result<U, GraphicsProbeError>,
) -> (Vec<U>, Vec<String>) {
    let mut working = Vec::new();
    let mut failures = Vec::new();
    for candidates in [hardware, software] {
        if !working.is_empty() {
            break;
        }
        for candidate in candidates {
            match probe(candidate) {
                Ok(adapter) => working.push(adapter),
                Err(error) => failures.push(error.to_string()),
            }
        }
    }
    (working, failures)
}

pub(super) fn device_limits_for_backend(
    backend: wgpu::Backend,
    supported: &wgpu::Limits,
) -> wgpu::Limits {
    let base_limits = if backend == wgpu::Backend::Gl {
        wgpu::Limits::downlevel_webgl2_defaults()
    } else {
        wgpu::Limits::default()
    };
    wgpu::Limits {
        max_texture_dimension_2d: MAX_RENDER_TEXTURE_DIMENSION,
        max_buffer_size: supported.max_buffer_size,
        ..base_limits
    }
    .or_worse_values_from(supported)
}

fn device_descriptor_for_adapter(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    let info = adapter.get_info();
    let supported = adapter.limits();
    let required_limits = device_limits_for_backend(info.backend, &supported);
    tracing::info!(
        backend = ?info.backend,
        device_type = ?info.device_type,
        max_texture_dimension_2d = supported.max_texture_dimension_2d,
        requested_max_texture_dimension_2d = required_limits.max_texture_dimension_2d,
        "wgpu adapter selected"
    );
    wgpu::DeviceDescriptor {
        label: Some("occluview wgpu device"),
        required_limits,
        ..Default::default()
    }
}

pub(super) fn root_viewport_builder(window_title: &str) -> egui::ViewportBuilder {
    let builder = egui::ViewportBuilder::default()
        .with_inner_size(DEFAULT_WINDOW_SIZE)
        .with_title(window_title)
        .with_icon(load_window_icon());

    #[cfg(target_os = "linux")]
    {
        builder.with_app_id(crate::LINUX_DESKTOP_APP_ID)
    }

    #[cfg(not(target_os = "linux"))]
    {
        builder
    }
}

fn push_diagnostics_header(report: &mut String, backends: wgpu::Backends, adapter_count: usize) {
    push_line(report, format_args!("OccluView graphics diagnostics"));
    push_line(
        report,
        format_args!("version: {}", env!("CARGO_PKG_VERSION")),
    );
    push_line(report, format_args!("backends: {backends:?}"));
    push_line(
        report,
        format_args!(
            "WGPU_BACKEND: {}",
            std::env::var("WGPU_BACKEND").unwrap_or_else(|_| "<unset>".to_string())
        ),
    );
    push_line(
        report,
        format_args!(
            "WGPU_POWER_PREF: {}",
            std::env::var("WGPU_POWER_PREF").unwrap_or_else(|_| "<unset>".to_string())
        ),
    );
    push_line(
        report,
        format_args!(
            "{LIVE_MSAA_ENV}: {}",
            std::env::var(LIVE_MSAA_ENV).unwrap_or_else(|_| "<unset>".to_string())
        ),
    );
    push_line(
        report,
        format_args!("DISPLAY: {}", environment_state("DISPLAY")),
    );
    push_line(
        report,
        format_args!("WAYLAND_DISPLAY: {}", environment_state("WAYLAND_DISPLAY")),
    );
    push_line(report, format_args!("adapters: {adapter_count}"));
}

fn describe_diagnostics_adapter(
    report: &mut String,
    index: usize,
    adapter: &wgpu::Adapter,
) -> Option<AdapterIdentity> {
    let info = adapter.get_info();
    let supported = adapter.limits();
    let requested = device_limits_for_backend(info.backend, &supported);
    push_line(report, format_args!("adapter[{index}]:"));
    push_line(report, format_args!("  name: {}", info.name));
    push_line(report, format_args!("  backend: {}", info.backend));
    push_line(
        report,
        format_args!("  device_type: {:?}", info.device_type),
    );
    push_line(report, format_args!("  driver: {}", info.driver));
    push_line(report, format_args!("  driver_info: {}", info.driver_info));
    push_line(
        report,
        format_args!(
            "  max_texture_dimension_2d: supported={} requested={}",
            supported.max_texture_dimension_2d, requested.max_texture_dimension_2d
        ),
    );
    push_line(
        report,
        format_args!(
            "  msaa{count}_preflight: {}",
            if adapter_supports_preflight_msaa_4(adapter) {
                "supported"
            } else {
                "unsupported"
            },
            count = LIVE_MSAA_SAMPLE_COUNT,
        ),
    );
    match pollster::block_on(adapter.request_device(&device_descriptor_for_adapter(adapter))) {
        Ok((_device, _queue)) => {
            push_line(report, format_args!("  device_request: ok"));
            Some(AdapterIdentity::from_adapter(adapter))
        }
        Err(error) => {
            push_line(report, format_args!("  device_request: error: {error}"));
            None
        }
    }
}

fn graphics_diagnostics_report() -> String {
    let (descriptor, power_preference) = native_graphics_profile();
    let backends = descriptor.backends;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(backends));
    let mut report = String::new();
    push_diagnostics_header(&mut report, backends, adapters.len());
    if adapters.is_empty() {
        push_line(&mut report, format_args!("adapter_result: none"));
        return report;
    }

    let mut working_identities: Vec<AdapterIdentity> = Vec::new();
    for (index, adapter) in adapters.iter().enumerate() {
        if let Some(identity) = describe_diagnostics_adapter(&mut report, index, adapter) {
            working_identities.push(identity);
        }
    }
    let live_sample_count = live_sample_count_for(
        &working_identities,
        power_preference,
        live_msaa_override(std::env::var(LIVE_MSAA_ENV).ok().as_deref()),
    );
    push_line(
        &mut report,
        format_args!(
            "live_sample_count: {live_sample_count} (over {} adapter(s) that created a device)",
            working_identities.len()
        ),
    );
    report
}

pub(super) fn graphics_diagnostics_details(validation: Result<()>) -> String {
    match validation {
        Ok(()) => graphics_diagnostics_report(),
        Err(error) => format!(
            "OccluView graphics diagnostics\nversion: {}\nstatus: invalid_environment\nerror: {error:#}\n",
            env!("CARGO_PKG_VERSION")
        ),
    }
}

fn environment_state(name: &str) -> &'static str {
    if std::env::var_os(name).is_some() {
        "set"
    } else {
        "unset"
    }
}
