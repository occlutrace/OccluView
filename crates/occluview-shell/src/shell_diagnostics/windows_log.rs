use std::sync::{mpsc, Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
    REG_DWORD, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppDataLow, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

use super::{
    Adapter, Component, ErrorClass, Event, EventInput, Outcome, ProcessContext, Stage,
    append_diagnostic_line, diagnostic_switch_enabled, error_class_for_shell_error,
};
use crate::ShellError;

/// Events buffered for the writer thread; new events are dropped while it is full.
const DIAGNOSTIC_QUEUE_CAPACITY: usize = 16;

const DIAGNOSTIC_REGISTRY_KEY: PCWSTR = w!("Software\\OccluTrace\\OccluView\\Diagnostics");

const DIAGNOSTIC_ENABLED_VALUE: PCWSTR = w!("ShellEventLogEnabled");

/// Alternate switch name.
const LEGACY_DIAGNOSTIC_ENABLED_VALUE: PCWSTR = w!("PreviewFailureLogEnabled");

const ERROR_SUCCESS: u32 = 0;

static DIAGNOSTIC_SENDER: OnceLock<mpsc::SyncSender<Event>> = OnceLock::new();

static DIAGNOSTIC_WRITER_INIT: OnceLock<Mutex<()>> = OnceLock::new();

/// Start the writer thread when the registry switch enables diagnostics.
pub(crate) fn prepare_writer() {
    let _ = diagnostic_sender();
}

/// Queue a fixed lifecycle event; no I/O on the COM callback.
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

/// Queue a failure event, reduced to its class; the error message is not recorded.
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

/// Queue a failure event with `error_class`; the error message is not recorded.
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

    // The writer thread outlives the activation, so pin the DLL module before spawning it.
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
    let _ = DIAGNOSTIC_SENDER.set(sender);
    DIAGNOSTIC_SENDER.get()
}

fn diagnostic_writer_init_mutex() -> &'static Mutex<()> {
    DIAGNOSTIC_WRITER_INIT.get_or_init(|| Mutex::new(()))
}

fn write_shell_event(event: Event) {
    // Recheck the switch so disabling diagnostics also discards queued events.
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
    diagnostic_switch_value(DIAGNOSTIC_ENABLED_VALUE)
}

fn legacy_preview_diagnostic_switch_value() -> Option<u32> {
    diagnostic_switch_value(LEGACY_DIAGNOSTIC_ENABLED_VALUE)
}

fn diagnostic_switch_value(name: PCWSTR) -> Option<u32> {
    let mut key = HKEY::default();
    // SAFETY: `key` is a stack out-param and the literal is NUL-terminated.
    let open = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            DIAGNOSTIC_REGISTRY_KEY,
            None,
            KEY_QUERY_VALUE,
            &raw mut key,
        )
    };
    if open.0 != ERROR_SUCCESS {
        return None;
    }
    let value = query_registry_dword(key, name);
    // SAFETY: `key` was opened successfully above.
    let _ = unsafe { RegCloseKey(key) };
    value
}

fn query_registry_dword(key: HKEY, name: PCWSTR) -> Option<u32> {
    let mut value_type = REG_VALUE_TYPE::default();
    let mut bytes = [0_u8; 4];
    let mut byte_len = u32::try_from(bytes.len()).ok()?;
    // SAFETY: `bytes` is a four-byte output buffer with `byte_len` set to its size; `name` is NUL-terminated.
    let query = unsafe {
        RegQueryValueExW(
            key,
            name,
            None,
            Some(&raw mut value_type),
            Some(bytes.as_mut_ptr()),
            Some(&raw mut byte_len),
        )
    };
    if query.0 == ERROR_SUCCESS && value_type == REG_DWORD && byte_len >= 4 {
        Some(u32::from_le_bytes(bytes))
    } else {
        None
    }
}

fn local_app_data_low_directory() -> Option<std::path::PathBuf> {
    let raw_directory =
        // SAFETY: Windows allocates a NUL-terminated result on success; `None` selects the current token.
        unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppDataLow, KF_FLAG_DEFAULT, None).ok()? };
    // SAFETY: `raw_directory` is the NUL-terminated buffer returned above.
    let directory = unsafe { raw_directory.to_string().ok() };
    // SAFETY: SHGetKnownFolderPath allocates with the COM task allocator.
    unsafe { CoTaskMemFree(Some(raw_directory.0.cast())) };
    directory.map(std::path::PathBuf::from)
}
