//! Windows file-backed diagnostic log writer, opt-in registry switches, and event queue.

use std::sync::{Mutex, OnceLock, mpsc};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_LocalAppDataLow, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{PCWSTR, w};

use super::{
    Adapter, Component, ErrorClass, Event, EventInput, Outcome, ProcessContext, Stage,
    append_diagnostic_line, diagnostic_switch_enabled, error_class_for_shell_error,
};
use crate::ShellError;

const DIAGNOSTIC_QUEUE_CAPACITY: usize = 16;

const DIAGNOSTIC_REGISTRY_KEY: PCWSTR = w!("Software\\OccluTrace\\OccluView\\Diagnostics");

const DIAGNOSTIC_ENABLED_VALUE: PCWSTR = w!("ShellEventLogEnabled");

const LEGACY_DIAGNOSTIC_ENABLED_VALUE: PCWSTR = w!("PreviewFailureLogEnabled");

static DIAGNOSTIC_SENDER: OnceLock<mpsc::SyncSender<Event>> = OnceLock::new();

static DIAGNOSTIC_WRITER_INIT: OnceLock<Mutex<()>> = OnceLock::new();

pub(crate) fn prepare_writer() {
    // Best-effort diagnostics sender initialization.
    let _ = diagnostic_sender();
}

pub(crate) fn record_event(
    component: Component,
    stage: Stage,
    outcome: Outcome,
    adapter: Adapter,
    elapsed_ms: u64,
) {
    enqueue_diagnostic_event(Event::without_error(
        EventInput {
            component,
            stage,
            adapter,
            elapsed_ms,
        },
        outcome,
        current_diagnostic_process(),
    ));
}

pub(crate) fn record_shell_error(
    error: &ShellError,
    component: Component,
    stage: Stage,
    adapter: Adapter,
    elapsed_ms: u64,
) {
    record_shell_failure(
        component,
        stage,
        adapter,
        error_class_for_shell_error(error),
        elapsed_ms,
    );
}

pub(crate) fn record_shell_failure(
    component: Component,
    stage: Stage,
    adapter: Adapter,
    error_class: ErrorClass,
    elapsed_ms: u64,
) {
    enqueue_diagnostic_event(Event::failure(
        EventInput {
            component,
            stage,
            adapter,
            elapsed_ms,
        },
        error_class,
        current_diagnostic_process(),
    ));
}

fn enqueue_diagnostic_event(event: Event) {
    if let Some(sender) = DIAGNOSTIC_SENDER.get() {
        // Diagnostics are best-effort, a full queue or closed receiver drops the event.
        let _ = sender.try_send(event);
    }
}

fn diagnostic_sender() -> Option<&'static mpsc::SyncSender<Event>> {
    if !diagnostics_opt_in() {
        return None;
    }
    if let Some(sender) = DIAGNOSTIC_SENDER.get() {
        return Some(sender);
    }

    let _guard = diagnostic_writer_init_mutex().lock().ok()?;
    if let Some(sender) = DIAGNOSTIC_SENDER.get() {
        return Some(sender);
    }

    crate::com::own_pinned_dll_module().ok()?;
    let (sender, receiver) = mpsc::sync_channel(DIAGNOSTIC_QUEUE_CAPACITY);
    std::thread::Builder::new()
        .name("occluview-shell-diagnostics".to_owned())
        .spawn(move || {
            while let Ok(event) = receiver.recv() {
                write_shell_event(event);
            }
        })
        .ok()?;
    // The init mutex is held and the slot is empty, so the set succeeds.
    let _ = DIAGNOSTIC_SENDER.set(sender);
    DIAGNOSTIC_SENDER.get()
}

fn diagnostic_writer_init_mutex() -> &'static Mutex<()> {
    DIAGNOSTIC_WRITER_INIT.get_or_init(|| Mutex::new(()))
}

fn write_shell_event(event: Event) {
    if !diagnostics_opt_in() {
        return;
    }
    let Some(root) = local_app_data_low_directory() else {
        return;
    };
    let log = root
        .join("OccluView")
        .join("diagnostics")
        .join("shell-events.jsonl");
    // Diagnostics are best-effort, log write errors are ignored.
    let _ = append_diagnostic_line(&log, &event.json_line());
}

fn diagnostics_opt_in() -> bool {
    diagnostic_switch_enabled(shell_diagnostic_switch_value())
        || diagnostic_switch_enabled(legacy_preview_diagnostic_switch_value())
}

fn current_diagnostic_process() -> ProcessContext {
    ProcessContext {
        timestamp_unix_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
        process_id: std::process::id(),
    }
}

fn shell_diagnostic_switch_value() -> Option<u32> {
    crate::com::query_hkcu_dword(DIAGNOSTIC_REGISTRY_KEY, DIAGNOSTIC_ENABLED_VALUE)
}

fn legacy_preview_diagnostic_switch_value() -> Option<u32> {
    crate::com::query_hkcu_dword(DIAGNOSTIC_REGISTRY_KEY, LEGACY_DIAGNOSTIC_ENABLED_VALUE)
}

fn local_app_data_low_directory() -> Option<std::path::PathBuf> {
    let raw_directory =
        // SAFETY: Windows allocates a NUL-terminated result on success; `None` selects the
        // current token.
        unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppDataLow, KF_FLAG_DEFAULT, None).ok()? };
    // SAFETY: `raw_directory` is the NUL-terminated buffer returned above.
    let directory = unsafe { raw_directory.to_string().ok() };
    // SAFETY: SHGetKnownFolderPath allocates with the COM task allocator.
    unsafe { CoTaskMemFree(Some(raw_directory.0.cast())) };
    directory.map(std::path::PathBuf::from)
}
