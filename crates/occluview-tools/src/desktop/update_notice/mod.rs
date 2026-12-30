//! Update check, download, and install notice: the check runs at launch when
//! enabled and on request; downloading and installing start from a button.
//! Network access and signature verification live in `occluview-update`; any
//! set `OCCLUVIEW_NO_UPDATE_CHECK` disables the check.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use eframe::egui;
use occluview_update::{AvailableUpdate, UpdateError};

use crate::desktop::paths::app_state_dir;
use crate::i18n::catalog::args;
use crate::i18n::{LocaleManager, message_id};
use crate::ui::icons::{AppIcon, paint};
use crate::ui::theme;

const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(120);

/// Padding subtracted from the content rect when sizing the notice window.
const NOTICE_WIDTH_MARGIN_PX: f32 = 32.0;

/// Minimum width of the update notice window, in points.
const NOTICE_MIN_WIDTH_PX: f32 = 80.0;

/// Maximum width of the update notice window, in points.
const NOTICE_MAX_WIDTH_PX: f32 = 416.0;

/// Size of the update notice icon, in points.
const NOTICE_ICON_PX: f32 = 18.0;

/// Maximum height of the release-notes scroll area, in points.
const RELEASE_NOTES_MAX_HEIGHT_PX: f32 = 144.0;

/// Integer permille scale used for download progress.
const PROGRESS_PERMILLE: u64 = 1000;

/// Uppercase-bound permille limit for download progress.
const PROGRESS_PERMILLE_LIMIT: u16 = 1000;

/// Floating-point permille scale used for download progress.
const PROGRESS_PERMILLE_F32: f32 = 1000.0;

const CHECK_WORKER_STOPPED: &str = "update-check-worker-stopped";
const DOWNLOAD_WORKER_STOPPED: &str = "update-download-worker-stopped";
const NO_DOWNLOAD_DIR: &str = "update-no-download-dir";
const DOWNLOAD_START_FAILED_PREFIX: &str = "update-download-start-failed:";

/// Localize an internal update failure; backend error text passes through unchanged.
pub fn update_failure_text(message: &str, locale: &LocaleManager) -> String {
    match message {
        CHECK_WORKER_STOPPED => locale.tr(message_id!("update-check-worker-stopped")),
        DOWNLOAD_WORKER_STOPPED => locale.tr(message_id!("update-download-worker-stopped")),
        NO_DOWNLOAD_DIR => locale.tr(message_id!("update-no-download-dir")),
        _ => message
            .strip_prefix(DOWNLOAD_START_FAILED_PREFIX)
            .map_or_else(
                || message.to_owned(),
                |detail| {
                    locale.tr_with(
                        message_id!("update-download-start-failed"),
                        &[("detail", detail)],
                    )
                },
            ),
    }
}

fn schedule_worker_poll(ctx: &egui::Context) {
    ctx.request_repaint_after(WORKER_POLL_INTERVAL);
}

fn skipped_version_path() -> Option<PathBuf> {
    app_state_dir().map(|dir| dir.join("skipped-update"))
}

fn load_skipped_version() -> Option<String> {
    let path = skipped_version_path()?;
    let bytes = occluview_formats::read_regular_file(&path).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn store_skipped_version(version: &str) {
    let Some(path) = skipped_version_path() else {
        return;
    };
    if let Some(dir) = path.parent()
        && let Err(error) = std::fs::create_dir_all(dir)
    {
        tracing::warn!(error = ?error, "could not create the skipped-version folder");
        return;
    }
    // A failed write only means the release is offered again next launch.
    if let Err(error) = std::fs::write(path, version) {
        tracing::warn!(error = ?error, "could not remember the skipped version");
    }
}

enum DownloadEvent {
    Progress(u64, Option<u64>),
    Done(PathBuf),
    Failed(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct DownloadDrain {
    finished: bool,
    repaint: bool,
}

enum Phase {
    Idle,
    Available(AvailableUpdate),
    Downloading {
        update: AvailableUpdate,
        received: u64,
        total: Option<u64>,
    },
    Ready {
        update: AvailableUpdate,
        installer: PathBuf,
    },
    Failed(String),
    Dismissed,
}

/// Result of the most recent update check, shown in the settings panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheckStatus {
    /// No update check has been started yet.
    Idle,
    /// Update checks are turned off by the environment override.
    Disabled,
    /// An update check is in progress.
    Checking,
    /// The installed version is up to date.
    Current,
    /// A newer version is available; holds its version string.
    Available(String),
    /// The user skipped a version; holds its version string.
    Skipped(String),
    /// The last check failed; holds the error message.
    Failed(String),
}

type CheckResult = Result<Option<AvailableUpdate>, UpdateError>;

type InstallResult = Result<(), UpdateError>;

/// Update check, download, and install-notice state owned by the UI thread.
pub struct UpdateNotice {
    phase: Phase,
    check_status: UpdateCheckStatus,
    check_rx: Option<mpsc::Receiver<CheckResult>>,
    download_rx: Option<mpsc::Receiver<DownloadEvent>>,
    install_rx: Option<mpsc::Receiver<InstallResult>>,
}

/// Directory for downloaded installers; on Unix, `occluview_update::download_update`
/// refuses a symlink, a non-directory, or a group- or other-writable directory.
fn update_download_dir() -> Option<PathBuf> {
    app_state_dir().map(|dir| dir.join("updates"))
}

impl UpdateNotice {
    /// Start the once-per-launch check. The env var overrides the setting.
    pub fn begin_check(setting_enabled: bool) -> Self {
        let mut notice = Self::idle();
        if std::env::var_os("OCCLUVIEW_NO_UPDATE_CHECK").is_some() {
            notice.check_status = UpdateCheckStatus::Disabled;
            return notice;
        }
        if setting_enabled {
            notice.spawn_check();
        }
        notice
    }

    fn idle() -> Self {
        Self {
            phase: Phase::Idle,
            check_status: UpdateCheckStatus::Idle,
            check_rx: None,
            download_rx: None,
            install_rx: None,
        }
    }

    fn spawn_check(&mut self) {
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new()
            .name("occluview-update-check".to_string())
            .spawn(move || {
                let result = occluview_update::check_for_update(env!("CARGO_PKG_VERSION"));
                send_check_result(&tx, result);
            }) {
            Ok(_) => {
                self.check_status = UpdateCheckStatus::Checking;
                self.check_rx = Some(rx);
            }
            Err(error) => {
                self.check_status = UpdateCheckStatus::Failed(error.to_string());
            }
        }
    }

    /// Start a manual check unless one is in flight; the environment override wins.
    pub fn request_check(&mut self, ctx: &egui::Context) {
        if std::env::var_os("OCCLUVIEW_NO_UPDATE_CHECK").is_some() {
            self.check_status = UpdateCheckStatus::Disabled;
        } else if self.check_rx.is_none() {
            self.spawn_check();
            if self.check_rx.is_some() {
                schedule_worker_poll(ctx);
            }
        }
    }

    /// Status of the most recent check for the settings panel.
    pub fn check_status(&self) -> &UpdateCheckStatus {
        &self.check_status
    }

    fn offer(&mut self, update: AvailableUpdate) {
        if !matches!(self.phase, Phase::Downloading { .. } | Phase::Ready { .. }) {
            self.phase = Phase::Available(update);
        }
    }

    fn dismiss_stale_offer(&mut self) {
        if matches!(self.phase, Phase::Available(_)) {
            self.phase = Phase::Dismissed;
        }
    }

    fn mark_skipped(&mut self, version: String) {
        self.check_status = UpdateCheckStatus::Skipped(version);
        self.phase = Phase::Dismissed;
    }

    fn skip_update(&mut self, version: String) {
        store_skipped_version(&version);
        self.mark_skipped(version);
    }

    fn finish_check(&mut self, result: CheckResult) {
        match result {
            Err(error) => {
                self.check_status = UpdateCheckStatus::Failed(error.to_string());
            }
            Ok(None) => {
                self.check_status = UpdateCheckStatus::Current;
                self.dismiss_stale_offer();
            }
            Ok(Some(update)) => {
                let version = update.version.to_string();
                if load_skipped_version().as_deref() == Some(version.as_str()) {
                    self.check_status = UpdateCheckStatus::Skipped(version);
                    self.dismiss_stale_offer();
                } else {
                    self.check_status = UpdateCheckStatus::Available(version);
                    self.offer(update);
                }
            }
        }
    }

    /// Drain worker results and download events, and reschedule polling while work is active.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.drain_events(ctx);
        if self.check_status == UpdateCheckStatus::Checking {
            schedule_worker_poll(ctx);
        }
    }

    /// Draw the current notice state without consuming worker events.
    pub fn show(&mut self, ctx: &egui::Context, locale: &LocaleManager, can_install: bool) {
        match &self.phase {
            Phase::Idle | Phase::Dismissed => {}
            _ => self.draw_window(ctx, locale, can_install),
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.check_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.check_rx = None;
                    self.finish_check(result);
                    ctx.request_repaint();
                }
                Err(TryRecvError::Disconnected) => {
                    self.check_rx = None;
                    self.check_status = UpdateCheckStatus::Failed(CHECK_WORKER_STOPPED.to_string());
                    ctx.request_repaint();
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.download_rx {
            let outcome = drain_download_events(&mut self.phase, rx);
            if outcome.repaint {
                ctx.request_repaint();
            }
            if outcome.finished {
                self.download_rx = None;
            }
        }
        if let Some(rx) = &self.install_rx {
            match rx.try_recv() {
                Ok(Ok(())) => {
                    self.install_rx = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Ok(Err(error)) => {
                    self.install_rx = None;
                    self.phase = Phase::Failed(error.to_string());
                    ctx.request_repaint();
                }
                Err(TryRecvError::Disconnected) => {
                    self.install_rx = None;
                    let message = "the update installer could not be started";
                    self.phase = Phase::Failed(message.to_string());
                    ctx.request_repaint();
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if matches!(self.phase, Phase::Downloading { .. }) || self.install_rx.is_some() {
            schedule_worker_poll(ctx);
        }
    }

    fn draw_window(&mut self, ctx: &egui::Context, locale: &LocaleManager, can_install: bool) {
        let mut next_phase: Option<Phase> = None;
        let mut start_download: Option<AvailableUpdate> = None;
        let mut start_install: Option<(AvailableUpdate, PathBuf)> = None;
        let mut skipped_version: Option<String> = None;
        let mut open = true;
        let allows_close =
            !matches!(self.phase, Phase::Downloading { .. }) && self.install_rx.is_none();
        let window = theme::window(
            theme::ThemeTokens::from_context(ctx),
            locale.tr(message_id!("update-window-title")),
            (ctx.content_rect().width() - NOTICE_WIDTH_MARGIN_PX)
                .clamp(NOTICE_MIN_WIDTH_PX, NOTICE_MAX_WIDTH_PX),
        )
        .id(egui::Id::new("occluview-update-notice"))
        .constrain_to(ctx.content_rect().shrink(theme::metrics::SPACE_L))
        .open(&mut open)
        .close_label(locale.tr(message_id!("help-close")))
        .close_enabled(allows_close)
        .resizable(false)
        .collapsible(false)
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            egui::vec2(-theme::metrics::SPACE_XL, -theme::metrics::SPACE_XL),
        );
        let shown = window.show(ctx, |ui| {
            theme::window_contents(ui, ctx.content_rect().height(), |ui| match &self.phase {
                Phase::Available(update) => {
                    draw_available(
                        ui,
                        locale,
                        update,
                        AvailableChoices {
                            start_download: &mut start_download,
                            next_phase: &mut next_phase,
                            skipped_version: &mut skipped_version,
                        },
                    );
                }
                Phase::Downloading {
                    update,
                    received,
                    total,
                } => draw_downloading(ui, locale, update, *received, *total),
                Phase::Ready { update, installer } => {
                    draw_ready(
                        ui,
                        locale,
                        ReadyNotice {
                            update,
                            installer,
                            can_install,
                            installing: self.install_rx.is_some(),
                            start_install: &mut start_install,
                            next_phase: &mut next_phase,
                        },
                    );
                }
                Phase::Failed(message) => draw_failed(ui, locale, message, &mut next_phase),
                Phase::Idle | Phase::Dismissed => {}
            });
        });
        if let Some(shown) = shown {
            theme::ring_window_title(ctx, &shown.response);
        }
        self.apply_notice_actions(
            ctx,
            NoticeActions {
                open,
                skipped_version,
                start_download,
                start_install,
                next_phase,
            },
        );
    }

    fn apply_notice_actions(&mut self, ctx: &egui::Context, actions: NoticeActions) {
        let NoticeActions {
            open,
            skipped_version,
            start_download,
            start_install,
            next_phase,
        } = actions;
        let next_phase = if open {
            next_phase
        } else {
            Some(Phase::Dismissed)
        };
        if let Some(version) = skipped_version {
            self.skip_update(version);
        } else if let Some(update) = start_download {
            self.phase = self.start_download(update);
            if self.download_rx.is_some() {
                schedule_worker_poll(ctx);
            }
        } else if let Some((update, installer)) = start_install {
            self.start_install(update, installer);
            if self.install_rx.is_some() {
                schedule_worker_poll(ctx);
            }
        } else if let Some(phase) = next_phase {
            self.phase = phase;
        }
    }

    fn start_download(&mut self, update: AvailableUpdate) -> Phase {
        let (tx, rx) = mpsc::channel();
        let worker_update = update.clone();
        let spawn = std::thread::Builder::new()
            .name("occluview-update-download".to_string())
            .spawn(move || {
                let Some(dest) = update_download_dir() else {
                    send_download_event(&tx, DownloadEvent::Failed(NO_DOWNLOAD_DIR.to_string()));
                    return;
                };
                let mut report = |received, total| {
                    send_download_event(&tx, DownloadEvent::Progress(received, total));
                };
                match occluview_update::download_update(&worker_update, &dest, &mut report) {
                    Ok(installer) => {
                        send_download_event(&tx, DownloadEvent::Done(installer));
                    }
                    Err(error) => {
                        send_download_event(&tx, DownloadEvent::Failed(error.to_string()));
                    }
                }
            });
        match spawn {
            Ok(_) => {
                self.download_rx = Some(rx);
                Phase::Downloading {
                    update,
                    received: 0,
                    total: None,
                }
            }
            Err(error) => Phase::Failed(format!("{DOWNLOAD_START_FAILED_PREFIX}{error}")),
        }
    }

    fn start_install(&mut self, update: AvailableUpdate, installer: PathBuf) {
        let (tx, rx) = mpsc::channel();
        let spawn = std::thread::Builder::new()
            .name("occluview-update-install".to_string())
            .spawn(move || {
                let result = occluview_update::verify_and_launch_installer(&update, &installer);
                send_install_result(&tx, result);
            });
        match spawn {
            Ok(_) => self.install_rx = Some(rx),
            Err(error) => self.phase = Phase::Failed(error.to_string()),
        }
    }
}

struct NoticeActions {
    open: bool,
    skipped_version: Option<String>,
    start_download: Option<AvailableUpdate>,
    start_install: Option<(AvailableUpdate, PathBuf)>,
    next_phase: Option<Phase>,
}

fn send_check_result(tx: &mpsc::Sender<CheckResult>, result: CheckResult) {
    // The UI may drop the receiver when the notice closes; the result is then discarded.
    drop(tx.send(result));
}

fn send_download_event(tx: &mpsc::Sender<DownloadEvent>, event: DownloadEvent) {
    // The UI may drop the receiver when the notice closes; the event is then discarded.
    drop(tx.send(event));
}

fn send_install_result(tx: &mpsc::Sender<InstallResult>, result: InstallResult) {
    // The UI may drop the receiver when the notice closes; the result is then discarded.
    drop(tx.send(result));
}

fn drain_download_events(
    phase: &mut Phase,
    events: &mpsc::Receiver<DownloadEvent>,
) -> DownloadDrain {
    let mut outcome = DownloadDrain::default();
    loop {
        match events.try_recv() {
            Ok(DownloadEvent::Progress(received, total)) => {
                if let Phase::Downloading {
                    received: current_received,
                    total: current_total,
                    ..
                } = phase
                {
                    *current_received = received;
                    *current_total = total;
                }
                outcome.repaint = true;
            }
            Ok(DownloadEvent::Done(installer)) => {
                if let Phase::Downloading { update, .. } = phase {
                    *phase = Phase::Ready {
                        update: update.clone(),
                        installer,
                    };
                }
                outcome.finished = true;
                outcome.repaint = true;
                break;
            }
            Ok(DownloadEvent::Failed(message)) => {
                *phase = Phase::Failed(message);
                outcome.finished = true;
                outcome.repaint = true;
                break;
            }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                *phase = Phase::Failed(DOWNLOAD_WORKER_STOPPED.into());
                outcome.finished = true;
                outcome.repaint = true;
                break;
            }
        }
    }
    outcome
}

struct AvailableChoices<'a> {
    start_download: &'a mut Option<AvailableUpdate>,
    next_phase: &'a mut Option<Phase>,
    skipped_version: &'a mut Option<String>,
}

/// The folded "what is new" row; returns whether the notes are showing.
fn release_notes_open(ui: &mut egui::Ui, label: &str) -> bool {
    let id = egui::Id::new("occluview-update-notes-open");
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    if theme::disclosure(ui, label, "", open).clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(id, open));
    }
    open
}

#[expect(
    clippy::too_many_lines,
    reason = "one window is laid out and painted in reading order"
)]
fn draw_available(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    update: &AvailableUpdate,
    choices: AvailableChoices<'_>,
) {
    let AvailableChoices {
        start_download,
        next_phase,
        skipped_version,
    } = choices;
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(
            egui::vec2(NOTICE_ICON_PX, NOTICE_ICON_PX),
            egui::Sense::hover(),
        );
        paint(
            ui.painter(),
            icon_rect,
            AppIcon::InstallUpdate,
            theme::ThemeTokens::from_ui(ui).text(),
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(locale.text_with(
                    message_id!("update-available-body"),
                    Some(&args(&[("version", &update.version.to_string())])),
                ))
                .color(theme::ThemeTokens::from_ui(ui).text())
                .strong(),
            )
            .wrap(),
        );
    });
    ui.label(
        egui::RichText::new(locale.text_with(
            message_id!("update-current-version"),
            Some(&args(&[("version", env!("CARGO_PKG_VERSION"))])),
        ))
        .color(theme::ThemeTokens::from_ui(ui).text_weak())
        .size(theme::metrics::WINDOW_SECONDARY_PX),
    );
    if let Some(notes) = update.notes.as_deref()
        && !notes.trim().is_empty()
        && release_notes_open(ui, &locale.tr(message_id!("update-notes")))
    {
        egui::ScrollArea::vertical()
            .id_salt("update-release-notes")
            .max_height(RELEASE_NOTES_MAX_HEIGHT_PX)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(notes.trim()).size(theme::metrics::WINDOW_SECONDARY_PX),
                    )
                    .wrap(),
                );
            });
    }
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, theme::metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            if theme::quiet_button(ui, &locale.tr(message_id!("update-skip")), true)
                .on_hover_text(locale.tr(message_id!("update-skip-tooltip")))
                .clicked()
            {
                *skipped_version = Some(update.version.to_string());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if update.downloadable() {
                    if theme::primary_action_button(
                        ui,
                        &locale.tr(message_id!("update-download")),
                        true,
                    )
                    .clicked()
                    {
                        *start_download = Some(update.clone());
                    }
                } else {
                    ui.hyperlink_to(
                        locale.tr(message_id!("update-open-release")),
                        "https://github.com/occlutrace/OccluView/releases/latest",
                    );
                }
                if theme::quiet_button(ui, &locale.tr(message_id!("update-later")), true).clicked()
                {
                    *next_phase = Some(Phase::Dismissed);
                }
            });
        },
    );
}

fn draw_downloading(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    update: &AvailableUpdate,
    received: u64,
    total: Option<u64>,
) {
    ui.label(
        egui::RichText::new(locale.tr_with(
            message_id!("update-downloading"),
            &[("version", &update.version.to_string())],
        ))
        .color(theme::ThemeTokens::from_ui(ui).text())
        .strong(),
    );
    if total.is_some_and(|total| total > 0) {
        ui.add(
            egui::ProgressBar::new(progress_fraction(received, total))
                .desired_width(ui.available_width())
                .show_percentage(),
        );
    } else {
        ui.spinner();
    }
}

struct ReadyNotice<'a> {
    update: &'a AvailableUpdate,
    installer: &'a Path,
    can_install: bool,
    installing: bool,
    start_install: &'a mut Option<(AvailableUpdate, PathBuf)>,
    next_phase: &'a mut Option<Phase>,
}

fn draw_ready(ui: &mut egui::Ui, locale: &LocaleManager, notice: ReadyNotice<'_>) {
    let ReadyNotice {
        update,
        installer,
        can_install,
        installing,
        start_install,
        next_phase,
    } = notice;
    ui.label(
        egui::RichText::new(locale.tr_with(
            message_id!("update-ready-title"),
            &[("version", &update.version.to_string())],
        ))
        .color(theme::ThemeTokens::from_ui(ui).text())
        .strong(),
    );
    let handoff_hint = if cfg!(target_os = "windows") {
        locale.tr(message_id!("update-ready-hint-windows"))
    } else {
        locale.tr(message_id!("update-ready-hint-other"))
    };
    let weak = theme::ThemeTokens::from_ui(ui).text_weak();
    theme::short_label(ui, &handoff_hint, |text| {
        text.color(weak).size(theme::metrics::WINDOW_SECONDARY_PX)
    });
    if !can_install {
        let warning = theme::ThemeTokens::from_ui(ui).warning();
        theme::short_label(ui, &locale.tr(message_id!("update-save-first")), |text| {
            text.color(warning)
        });
    }
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, theme::metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let install_label = locale.tr(message_id!("update-install-close"));
            if theme::primary_action_button(ui, &install_label, can_install && !installing)
                .clicked()
            {
                // Verified again on the worker thread: this click separates the
                // check from a privileged install and must not block the UI while
                // the launcher reports whether the installer started.
                *start_install = Some((update.clone(), installer.to_path_buf()));
            }
            if theme::quiet_button(ui, &locale.tr(message_id!("update-later")), !installing)
                .clicked()
            {
                *next_phase = Some(Phase::Dismissed);
            }
        },
    );
}

fn draw_failed(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    message: &str,
    next_phase: &mut Option<Phase>,
) {
    ui.label(
        egui::RichText::new(locale.tr(message_id!("update-failed-title")))
            .color(theme::ThemeTokens::from_ui(ui).text())
            .strong(),
    );
    ui.label(
        egui::RichText::new(update_failure_text(message, locale))
            .color(theme::ThemeTokens::from_ui(ui).danger())
            .size(theme::metrics::WINDOW_SECONDARY_PX),
    );
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, theme::metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if theme::primary_action_button(ui, &locale.tr(message_id!("update-dismiss")), true)
                .clicked()
            {
                *next_phase = Some(Phase::Dismissed);
            }
        },
    );
}

/// Downloaded fraction in `0.0..=1.0`.
fn progress_fraction(received: u64, total: Option<u64>) -> f32 {
    let Some(total) = total.filter(|&total| total > 0) else {
        return 0.0;
    };
    // In u128, so a large announced total cannot saturate the product.
    let permille = u128::from(received) * u128::from(PROGRESS_PERMILLE) / u128::from(total);
    let permille = u64::try_from(permille).unwrap_or(PROGRESS_PERMILLE);
    f32::from(u16::try_from(permille.min(PROGRESS_PERMILLE)).unwrap_or(PROGRESS_PERMILLE_LIMIT))
        / PROGRESS_PERMILLE_F32
}

#[cfg(test)]
mod tests;
