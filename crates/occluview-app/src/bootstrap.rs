//! Process entry, logging, graphics preflight, single-instance handoff,
//! crash reports, and fatal-startup notices.
// Unsafe code in this file is confined to the Windows AppUserModelID call.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use eframe::egui;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::app;
use crate::desktop::single_instance;
use crate::i18n::{LocaleManager, message_id};
use crate::live_viewport;

mod crash;

mod graphics;

mod notice;

use crash::{CrashLogLayer, SceneLoadLogLayer, append_startup_stage, write_report};
use graphics::{
    graphics_diagnostics_details, native_options, preflight_graphics_devices,
    validate_graphics_environment,
};
use notice::{show_diagnostics_message, show_fatal_notice};

/// Localized operator-facing text captured before logging and the panic hook are installed.
#[derive(Clone)]
#[allow(
    dead_code,
    reason = "Platform-specific notice paths read different StartupText fields."
)]
struct StartupText {
    window_title: String,
    startup_failure_heading: String,
    fatal_title: String,
    fatal_heading: String,
    fatal_report_saved: String,
    fatal_report_none: String,
    diagnostics_title: String,
    diagnostics_saved: String,
    diagnostics_none: String,
    diagnostic_report_label: String,
    native_path_peer_unsupported: String,
    native_path_handoff_unconfirmed: String,
    crash_report_title: String,
    crash_report_version_label: String,
    crash_report_thread_label: String,
    crash_report_location_label: String,
    crash_report_non_string_payload: String,
    crash_report_unknown_location: String,
    crash_report_unnamed_thread: String,
}

impl StartupText {
    fn load() -> Self {
        let state_dir = crate::desktop::app_paths::app_state_dir();
        let (locale, _) =
            LocaleManager::startup(state_dir.as_deref(), &crate::i18n::os::SystemLocaleSource);
        Self {
            window_title: locale.window_title(),
            startup_failure_heading: locale.tr(message_id!("startup-failure-heading")),
            fatal_title: locale.tr(message_id!("startup-fatal-title")),
            fatal_heading: locale.tr(message_id!("startup-fatal-heading")),
            fatal_report_saved: locale.tr(message_id!("startup-fatal-report-saved")),
            fatal_report_none: locale.tr(message_id!("startup-fatal-report-none")),
            diagnostics_title: locale.tr(message_id!("startup-diagnostics-title")),
            diagnostics_saved: locale.tr(message_id!("startup-diagnostics-saved")),
            diagnostics_none: locale.tr(message_id!("startup-diagnostics-none")),
            diagnostic_report_label: locale.tr(message_id!("startup-diagnostic-report-label")),
            native_path_peer_unsupported: locale
                .tr(message_id!("startup-native-path-peer-unsupported")),
            native_path_handoff_unconfirmed: locale
                .tr(message_id!("startup-native-path-handoff-unconfirmed")),
            crash_report_title: locale.tr(message_id!("crash-report-title")),
            crash_report_version_label: locale.tr(message_id!("crash-report-version-label")),
            crash_report_thread_label: locale.tr(message_id!("crash-report-thread-label")),
            crash_report_location_label: locale.tr(message_id!("crash-report-location-label")),
            crash_report_non_string_payload: locale
                .tr(message_id!("crash-report-non-string-payload")),
            crash_report_unknown_location: locale.tr(message_id!("crash-report-unknown-location")),
            crash_report_unnamed_thread: locale.tr(message_id!("crash-report-unnamed-thread")),
        }
    }
}

/// Ceiling for the 2D texture side requested from a device; also the layout
/// fallback when no device handle is available.
pub(crate) const MAX_RENDER_TEXTURE_DIMENSION: u32 = 8192;

/// Binary entry behind the library boundary: install the panic hook, then run
/// startup. A startup failure writes a crash report, shows a fatal notice, and
/// exits with status 1. A panic reaches the hook, which writes a report and
/// shows a fatal notice.
pub fn main_entry() {
    let text = StartupText::load();
    append_startup_stage("entry");
    install_panic_hook(text.clone());
    append_startup_stage("panic-hook-installed");
    if let Err(error) = run_startup(&text) {
        append_startup_stage("startup-failure");
        let details = format!("{}\n\n{error:#}", text.startup_failure_heading);
        let report_path = write_report("startup-failure", &details);
        show_fatal_notice(report_path.as_deref(), &details, &text);
        std::process::exit(1);
    }
    append_startup_stage("clean-exit");
}

fn initialize_logging() {
    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(env_filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(false)
                .compact(),
        )
        .with(CrashLogLayer)
        .with(SceneLoadLogLayer::from_environment())
        .init();
}

fn handle_early_exit_args(args: &crate::StartupArgs, text: &StartupText) -> Result<bool> {
    if args.version {
        print_version_line();
        return Ok(true);
    }
    if args.help {
        print_help();
        return Ok(true);
    }
    if args.shell_refresh {
        #[cfg(windows)]
        {
            crate::desktop::shell_refresh::notify_shell_associations_changed();
            return Ok(true);
        }
        #[cfg(not(windows))]
        {
            return Err(anyhow::anyhow!(
                "--shell-refresh is only available on Windows"
            ));
        }
    }
    if args.diagnostics {
        append_startup_stage("diagnostics");
        // Report the validation error instead of failing, so the report keeps the
        // error and diagnostics still attempts to write.
        let details = graphics_diagnostics_details(validate_graphics_environment());
        let report_path = require_report_path(write_report("graphics-diagnostics", &details))?;
        show_diagnostics_message(Some(&report_path), text);
        return Ok(true);
    }
    Ok(false)
}

/// Initialize logging, handle early-exit flags, validate graphics, acquire the
/// single-instance lock and run the eframe event loop. A startup failure returns
/// `Err`; a secondary instance forwards its paths and returns `Ok`.
fn run_startup(text: &StartupText) -> Result<()> {
    initialize_logging();
    append_startup_stage("logging-ready");

    set_process_app_user_model_id();

    let args = crate::parse_args();
    if handle_early_exit_args(&args, text)? {
        return Ok(());
    }
    validate_graphics_environment()?;

    // Shape, not identity: the crash ring must not see a scan path.
    tracing::info!(
        file_count = args.files.len(),
        formats = ?crate::file_extensions(&args.files),
        "OccluView starting"
    );
    let single_instance = single_instance::SingleInstance::acquire()?;
    if forward_to_running_instance(&single_instance, &args.files, text)? {
        return Ok(());
    }

    // Capture the launcher's activation token before eframe/winit can read it.
    let startup_activation_token = single_instance::capture_activation_token();
    let (app_activation_token, first_paint_activation_token) = if args.files.is_empty() {
        (None, startup_activation_token)
    } else {
        (startup_activation_token, None)
    };

    append_startup_stage("graphics-preflight");
    let graphics_preflight = preflight_graphics_devices()?;
    append_startup_stage("graphics-preflight-ok");
    append_startup_stage("graphics-init");
    let live_sample_count = graphics_preflight.live_sample_count;
    let native_options = native_options(&graphics_preflight, &text.window_title);

    // Finder delivers cold-launch documents before the app creator runs.
    single_instance::install_open_files_at_launch();

    eframe::run_native(
        &text.window_title,
        native_options,
        Box::new(move |cc| {
            crate::i18n::install_font_fallbacks(&cc.egui_ctx);
            single_instance::install_open_files();
            append_startup_stage("window-ready");
            let raise_target = single_instance::RaiseTarget::from_handles(cc, cc);
            if let Some(state) = cc.wgpu_render_state.as_ref() {
                crate::desktop::graphics_info::note_graphics(&state.adapter.get_info());
            }
            let live_viewport = cc.wgpu_render_state.as_ref().and_then(|state| {
                match live_viewport::LiveViewport::from_render_state(state, live_sample_count) {
                    Ok(viewport) => Some(viewport),
                    Err(e) => {
                        tracing::warn!(
                            error = ?e,
                            "live viewport unavailable; using offscreen fallback"
                        );
                        None
                    }
                }
            });
            append_startup_stage("renderer-ready");
            let app = app::OccluViewApp::new(
                cc.egui_ctx.clone(),
                args.files.clone(),
                live_viewport,
                app::StartupHandles {
                    single_instance,
                    raise_target,
                    activation_token: app_activation_token,
                },
            );
            let app: Box<dyn eframe::App> = if let Some(token) = first_paint_activation_token {
                Box::new(StartupNotificationCompletion {
                    inner: app,
                    token: Some(token),
                    gate: StartupNotificationGate::default(),
                })
            } else {
                Box::new(app)
            };
            append_startup_stage("app-ready");
            Ok(app)
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe: {e:?}"))?;

    append_startup_stage("event-loop-exited");

    Ok(())
}

fn forward_to_running_instance(
    single_instance: &single_instance::SingleInstance,
    files: &[PathBuf],
    text: &StartupText,
) -> Result<bool> {
    if !single_instance.is_secondary() {
        return Ok(false);
    }
    let activation_token = single_instance::capture_activation_token();
    if files.is_empty() {
        // No window opens in this process, so finish its launcher notification here.
        single_instance::complete_startup_notification(activation_token.as_deref());
        return Ok(true);
    }
    // Forward the activation token so the running viewer can claim focus.
    let request = single_instance::OpenRequest {
        paths: files.to_vec(),
        activation_token: activation_token.clone(),
    };
    if let Err(error) = single_instance::write_open_request(
        &request,
        &text.native_path_peer_unsupported,
        &text.native_path_handoff_unconfirmed,
    ) {
        single_instance::complete_startup_notification(activation_token.as_deref());
        return Err(error);
    }
    Ok(true)
}

/// First UI pass flags the follow-up frame that completes the startup notice.
#[derive(Default)]
struct StartupNotificationGate {
    first_ui_seen: bool,
}

impl StartupNotificationGate {
    /// True on the first UI pass, requesting one more frame after the first paint.
    fn request_follow_up_frame(&mut self) -> bool {
        if self.first_ui_seen {
            false
        } else {
            self.first_ui_seen = true;
            true
        }
    }
}

/// Completes the X11 startup notification only after the first frame has been painted.
struct StartupNotificationCompletion {
    inner: app::OccluViewApp,
    token: Option<String>,
    gate: StartupNotificationGate,
}

impl eframe::App for StartupNotificationCompletion {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        eframe::App::logic(&mut self.inner, ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(&mut self.inner, ui, frame);
        if self.token.is_none() {
            return;
        }
        if self.gate.request_follow_up_frame() {
            ui.ctx().request_repaint();
        } else {
            let token = self.token.take();
            single_instance::complete_startup_notification(token.as_deref());
        }
    }
}

/// `--version` for scripts and packaging checks, printed before the
/// single-instance handshake so it does not focus a running viewer.
#[expect(clippy::print_stdout, reason = "Version output belongs on stdout.")]
fn print_version_line() {
    println!("occluview {}", env!("CARGO_PKG_VERSION"));
}

#[expect(clippy::print_stdout, reason = "Help output belongs on stdout.")]
fn print_help() {
    println!(
        "OccluView {}\n\nUsage: occluview [OPTIONS] [FILE ...]\n\nOptions:\n  -h, --help       Show this help\n  -V, --version    Show the installed version\n      --diagnostics  Check graphics adapters without opening a window",
        env!("CARGO_PKG_VERSION")
    );
}

fn install_panic_hook(text: StartupText) {
    std::panic::set_hook(Box::new(move |panic_info| {
        append_startup_stage("panic");
        let details = format_panic_details(panic_info, &text);
        let report_path = write_report("panic", &details);
        show_fatal_notice(report_path.as_deref(), &details, &text);
    }));
}

fn format_panic_details(panic_info: &std::panic::PanicHookInfo<'_>, text: &StartupText) -> String {
    let payload = panic_info.payload().downcast_ref::<&str>().map_or_else(
        || {
            panic_info.payload().downcast_ref::<String>().map_or_else(
                || text.crash_report_non_string_payload.clone(),
                Clone::clone,
            )
        },
        |message| (*message).to_string(),
    );
    let location = panic_info.location().map_or_else(
        || text.crash_report_unknown_location.clone(),
        |location| {
            format!(
                "{}:{}:{}",
                location.file(),
                location.line(),
                location.column()
            )
        },
    );
    let thread = std::thread::current();
    let thread_name = thread
        .name()
        .unwrap_or(text.crash_report_unnamed_thread.as_str());
    format!(
        "{}\n{}: {}\n{}: {thread_name}\n{}: {location}\n\n{payload}",
        text.crash_report_title,
        text.crash_report_version_label,
        env!("CARGO_PKG_VERSION"),
        text.crash_report_thread_label,
        text.crash_report_location_label,
    )
}

fn require_report_path(report_path: Option<PathBuf>) -> Result<PathBuf> {
    report_path.ok_or_else(|| anyhow::anyhow!("could not write the graphics diagnostics report"))
}

fn load_window_icon() -> Arc<egui::IconData> {
    let bytes = include_bytes!("../assets/windows/occluview.png");
    let image = match image::load_from_memory(bytes) {
        Ok(image) => image.to_rgba8(),
        Err(error) => {
            tracing::warn!(?error, "embedded OccluView PNG icon failed to decode");
            return Arc::new(egui::IconData {
                rgba: vec![0, 0, 0, 0],
                width: 1,
                height: 1,
            });
        }
    };
    let (width, height) = image.dimensions();
    Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "Sets the Windows process AppUserModelID through the shell API."
)]
fn set_process_app_user_model_id() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::HSTRING;

    let app_id = HSTRING::from(crate::APP_USER_MODEL_ID);
    // SAFETY: `app_id` is a live NUL-terminated wide string and the call only reads it.
    if let Err(error) = unsafe { SetCurrentProcessExplicitAppUserModelID(&app_id) } {
        tracing::warn!(?error, "failed to set process AppUserModelID");
    }
}

#[cfg(not(windows))]
fn set_process_app_user_model_id() {}

#[cfg(test)]
mod tests;
