//! Opt-in lifecycle log for the Windows shell hosts.
//!
//! The log is `%LOCALAPPDATA%Low\OccluView\diagnostics\shell-events.jsonl`: one
//! JSON object per line with a fixed set of fields and enum strings. Scan names,
//! paths, mesh data, driver strings and error text are not written; a failure is
//! reduced to an error class. Key names and values are the log schema, so keep
//! them compatible with existing readers.
//!
//! A registry DWORD of 1 under `HKEY_CURRENT_USER\Software\OccluTrace\OccluView\Diagnostics`
//! (`ShellEventLogEnabled`, or the legacy `PreviewFailureLogEnabled`) enables
//! the writer when a host next starts a preview or thumbnail request. The switch
//! is rechecked for every queued event, so switching it off discards pending
//! events. Delivery is best effort: events are dropped when the queue is full or
//! the host exits before the writer drains it.
// The Win32 registry and known-folder calls are the only FFI here; every unsafe
// block carries a SAFETY comment.
#![cfg_attr(all(windows, feature = "diagnostic-logs"), allow(unsafe_code))]
// Test builds compile this module on every host, but the shell hosts that
// construct these events are Windows-only.
#![cfg_attr(test, allow(dead_code))]

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

#[cfg(all(windows, feature = "diagnostic-logs"))]
use std::sync::{mpsc, Mutex, OnceLock};

use occluview_render::RenderError;

#[cfg(all(windows, feature = "diagnostic-logs"))]
use windows::core::{w, PCWSTR};
#[cfg(all(windows, feature = "diagnostic-logs"))]
use windows::Win32::System::Com::CoTaskMemFree;
#[cfg(all(windows, feature = "diagnostic-logs"))]
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
    REG_DWORD, REG_VALUE_TYPE,
};
#[cfg(all(windows, feature = "diagnostic-logs"))]
use windows::Win32::UI::Shell::{FOLDERID_LocalAppDataLow, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

use crate::ShellError;

/// Ceiling for the log file, in bytes. Host processes do not coordinate their
/// appends, so racing writers can overshoot it by up to one line each. A file at
/// the ceiling accepts no further lines until it is deleted.
const MAX_DIAGNOSTIC_LOG_BYTES: u64 = 64 * 1024;
/// Events buffered for the writer thread; new events are dropped while it is full.
#[cfg(all(windows, feature = "diagnostic-logs"))]
const DIAGNOSTIC_QUEUE_CAPACITY: usize = 16;
#[cfg(all(windows, feature = "diagnostic-logs"))]
const DIAGNOSTIC_REGISTRY_KEY: PCWSTR = w!("Software\\OccluTrace\\OccluView\\Diagnostics");
#[cfg(all(windows, feature = "diagnostic-logs"))]
const DIAGNOSTIC_ENABLED_VALUE: PCWSTR = w!("ShellEventLogEnabled");
/// Older switch name, still read for installations that set only this value.
#[cfg(all(windows, feature = "diagnostic-logs"))]
const LEGACY_DIAGNOSTIC_ENABLED_VALUE: PCWSTR = w!("PreviewFailureLogEnabled");
#[cfg(all(windows, feature = "diagnostic-logs"))]
const ERROR_SUCCESS: u32 = 0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Component {
    Preview,
    Thumbnail,
}

impl Component {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Thumbnail => "thumbnail",
        }
    }

    const fn process_role(self) -> &'static str {
        match self {
            Self::Preview => "preview_host",
            Self::Thumbnail => "thumbnail_surrogate",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stage {
    Activation,
    SceneLoad,
    Adapter,
    Render,
    BitmapPublish,
    ComReturn,
}

impl Stage {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Activation => "activation",
            Self::SceneLoad => "scene_load",
            Self::Adapter => "adapter",
            Self::Render => "render",
            Self::BitmapPublish => "bitmap_publish",
            Self::ComReturn => "com_return",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Outcome {
    Started,
    Completed,
    Failed,
}

impl Outcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Adapter {
    NotObserved,
    Hardware,
    Fallback,
}

impl Adapter {
    const fn as_str(self) -> &'static str {
        match self {
            Self::NotObserved => "not_observed",
            Self::Hardware => "hardware",
            Self::Fallback => "fallback",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ErrorClass {
    None,
    Deadline,
    Renderer,
    Format,
    Windows,
    Transient,
}

impl ErrorClass {
    const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Deadline => "deadline",
            Self::Renderer => "renderer",
            Self::Format => "format",
            Self::Windows => "windows",
            Self::Transient => "transient",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Event {
    timestamp_unix_ms: u128,
    process_id: u32,
    component: Component,
    stage: Stage,
    outcome: Outcome,
    adapter: Adapter,
    error_class: ErrorClass,
    elapsed_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EventInput {
    component: Component,
    stage: Stage,
    adapter: Adapter,
    elapsed_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ProcessContext {
    timestamp_unix_ms: u128,
    process_id: u32,
}

impl Event {
    const fn without_error(input: EventInput, outcome: Outcome, process: ProcessContext) -> Self {
        Self {
            timestamp_unix_ms: process.timestamp_unix_ms,
            process_id: process.process_id,
            component: input.component,
            stage: input.stage,
            outcome,
            adapter: input.adapter,
            error_class: ErrorClass::None,
            elapsed_ms: input.elapsed_ms,
        }
    }

    const fn failure(input: EventInput, error_class: ErrorClass, process: ProcessContext) -> Self {
        Self {
            timestamp_unix_ms: process.timestamp_unix_ms,
            process_id: process.process_id,
            component: input.component,
            stage: input.stage,
            outcome: Outcome::Failed,
            adapter: input.adapter,
            error_class,
            elapsed_ms: input.elapsed_ms,
        }
    }

    /// One JSON object in a fixed field order, terminated by `\n`; keys and enum
    /// strings are the log schema.
    fn json_line(self) -> String {
        format!(
            concat!(
                "{{\"timestamp_unix_ms\":{},\"pid\":{},\"component\":\"{}\",",
                "\"process_role\":\"{}\",\"stage\":\"{}\",\"outcome\":\"{}\",",
                "\"adapter\":\"{}\",\"error_class\":\"{}\",\"elapsed_ms\":{}}}\n"
            ),
            self.timestamp_unix_ms,
            self.process_id,
            self.component.as_str(),
            self.component.process_role(),
            self.stage.as_str(),
            self.outcome.as_str(),
            self.adapter.as_str(),
            self.error_class.as_str(),
            self.elapsed_ms,
        )
    }
}

/// Classify an error for the log; the message is never recorded. `ShellError::Platform`
/// covers file, stream and preview-state failures too, all logged as `windows`.
const fn error_class_for_shell_error(error: &ShellError) -> ErrorClass {
    match error {
        ShellError::Render(RenderError::ReadbackTimeout { .. }) => {
            ErrorClass::Deadline
        }
        ShellError::Render(_) => ErrorClass::Renderer,
        ShellError::Format(_) => ErrorClass::Format,
        ShellError::Platform(_) => ErrorClass::Windows,
    }
}

/// Milliseconds since `started`, saturating at `u64::MAX`.
pub(crate) fn elapsed_ms_since(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Append one line while file length plus line length stays at or under the
/// ceiling; a full file and an over-cap line are both no-ops.
fn append_diagnostic_line(path: &Path, line: &str) -> std::io::Result<()> {
    let line_len = u64::try_from(line.len()).unwrap_or(MAX_DIAGNOSTIC_LOG_BYTES);
    if line_len > MAX_DIAGNOSTIC_LOG_BYTES {
        return Ok(());
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut log = OpenOptions::new().append(true).create(true).open(path)?;
    let current_len = log.metadata()?.len();
    if current_len > MAX_DIAGNOSTIC_LOG_BYTES.saturating_sub(line_len) {
        return Ok(());
    }
    log.write_all(line.as_bytes())
}

/// Only a DWORD value of exactly 1 enables the switch.
const fn diagnostic_switch_enabled(value: Option<u32>) -> bool {
    matches!(value, Some(1))
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
static DIAGNOSTIC_SENDER: OnceLock<mpsc::SyncSender<Event>> = OnceLock::new();
#[cfg(all(windows, feature = "diagnostic-logs"))]
static DIAGNOSTIC_WRITER_INIT: OnceLock<Mutex<()>> = OnceLock::new();

/// Start the writer thread when a diagnostic switch is enabled; otherwise does nothing.
#[cfg(all(windows, feature = "diagnostic-logs"))]
pub(crate) fn prepare_writer() {
    let _ = diagnostic_sender();
}

/// Queue a fixed lifecycle event; no I/O on the COM callback.
#[cfg(all(windows, feature = "diagnostic-logs"))]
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
#[cfg(all(windows, feature = "diagnostic-logs"))]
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

/// Queue a failure event with a caller-chosen error class.
#[cfg(all(windows, feature = "diagnostic-logs"))]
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

#[cfg(all(windows, feature = "diagnostic-logs"))]
fn enqueue_diagnostic_event(event: Event) {
    if let Some(sender) = DIAGNOSTIC_SENDER.get() {
        let _ = sender.try_send(event);
    }
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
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

#[cfg(all(windows, feature = "diagnostic-logs"))]
fn diagnostic_writer_init_mutex() -> &'static Mutex<()> {
    DIAGNOSTIC_WRITER_INIT.get_or_init(|| Mutex::new(()))
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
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

#[cfg(all(windows, feature = "diagnostic-logs"))]
fn diagnostics_opt_in() -> bool {
    diagnostic_switch_enabled(shell_diagnostic_switch_value())
        || diagnostic_switch_enabled(legacy_preview_diagnostic_switch_value())
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
fn current_diagnostic_process() -> ProcessContext {
    ProcessContext {
        timestamp_unix_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
        process_id: std::process::id(),
    }
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
fn shell_diagnostic_switch_value() -> Option<u32> {
    diagnostic_switch_value(DIAGNOSTIC_ENABLED_VALUE)
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
fn legacy_preview_diagnostic_switch_value() -> Option<u32> {
    diagnostic_switch_value(LEGACY_DIAGNOSTIC_ENABLED_VALUE)
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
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

#[cfg(all(windows, feature = "diagnostic-logs"))]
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

#[cfg(all(windows, feature = "diagnostic-logs"))]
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

#[cfg(test)]
mod tests;
