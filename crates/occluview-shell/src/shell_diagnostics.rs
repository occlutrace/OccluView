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
pub(crate) enum ShellDiagnosticComponent {
    Preview,
    Thumbnail,
}

impl ShellDiagnosticComponent {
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
pub(crate) enum ShellDiagnosticStage {
    Activation,
    SceneLoad,
    Adapter,
    Render,
    BitmapPublish,
    ComReturn,
}

impl ShellDiagnosticStage {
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
pub(crate) enum ShellDiagnosticOutcome {
    Started,
    Completed,
    Failed,
}

impl ShellDiagnosticOutcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ShellDiagnosticAdapter {
    NotObserved,
    Hardware,
    Fallback,
}

impl ShellDiagnosticAdapter {
    const fn as_str(self) -> &'static str {
        match self {
            Self::NotObserved => "not_observed",
            Self::Hardware => "hardware",
            Self::Fallback => "fallback",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ShellDiagnosticErrorClass {
    None,
    Deadline,
    Renderer,
    Format,
    Windows,
    Transient,
}

impl ShellDiagnosticErrorClass {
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
pub(crate) struct ShellDiagnosticEvent {
    timestamp_unix_ms: u128,
    process_id: u32,
    component: ShellDiagnosticComponent,
    stage: ShellDiagnosticStage,
    outcome: ShellDiagnosticOutcome,
    adapter: ShellDiagnosticAdapter,
    error_class: ShellDiagnosticErrorClass,
    elapsed_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ShellDiagnosticEventInput {
    pub(crate) component: ShellDiagnosticComponent,
    pub(crate) stage: ShellDiagnosticStage,
    pub(crate) adapter: ShellDiagnosticAdapter,
    pub(crate) elapsed_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ShellDiagnosticProcess {
    pub(crate) timestamp_unix_ms: u128,
    pub(crate) process_id: u32,
}

impl ShellDiagnosticEvent {
    pub(crate) const fn normal(
        input: ShellDiagnosticEventInput,
        outcome: ShellDiagnosticOutcome,
        process: ShellDiagnosticProcess,
    ) -> Self {
        Self {
            timestamp_unix_ms: process.timestamp_unix_ms,
            process_id: process.process_id,
            component: input.component,
            stage: input.stage,
            outcome,
            adapter: input.adapter,
            error_class: ShellDiagnosticErrorClass::None,
            elapsed_ms: input.elapsed_ms,
        }
    }

    pub(crate) const fn failure(
        input: ShellDiagnosticEventInput,
        error_class: ShellDiagnosticErrorClass,
        process: ShellDiagnosticProcess,
    ) -> Self {
        Self {
            timestamp_unix_ms: process.timestamp_unix_ms,
            process_id: process.process_id,
            component: input.component,
            stage: input.stage,
            outcome: ShellDiagnosticOutcome::Failed,
            adapter: input.adapter,
            error_class,
            elapsed_ms: input.elapsed_ms,
        }
    }

    /// One JSON object in a fixed field order, terminated by `\n`; keys and enum
    /// strings are the log schema.
    pub(crate) fn json_line(self) -> String {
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

/// Classify an error for the log; the message itself is never recorded.
const fn error_class_for_shell_error(error: &ShellError) -> ShellDiagnosticErrorClass {
    match error {
        ShellError::Render(RenderError::ReadbackTimeout { .. }) => {
            ShellDiagnosticErrorClass::Deadline
        }
        ShellError::Render(_) => ShellDiagnosticErrorClass::Renderer,
        ShellError::Format(_) => ShellDiagnosticErrorClass::Format,
        ShellError::Platform(_) => ShellDiagnosticErrorClass::Windows,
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
static DIAGNOSTIC_SENDER: OnceLock<mpsc::SyncSender<ShellDiagnosticEvent>> = OnceLock::new();
#[cfg(all(windows, feature = "diagnostic-logs"))]
static DIAGNOSTIC_WRITER_INIT: OnceLock<Mutex<()>> = OnceLock::new();

/// Start the writer thread when a diagnostic switch is enabled; otherwise does nothing.
#[cfg(all(windows, feature = "diagnostic-logs"))]
pub(crate) fn prepare_shell_diagnostics() {
    let _ = diagnostic_sender();
}

/// Queue a fixed lifecycle event; no I/O on the COM callback.
#[cfg(all(windows, feature = "diagnostic-logs"))]
pub(crate) fn record_event(
    component: ShellDiagnosticComponent,
    stage: ShellDiagnosticStage,
    outcome: ShellDiagnosticOutcome,
    adapter: ShellDiagnosticAdapter,
    elapsed_ms: u64,
) {
    enqueue_diagnostic_event(ShellDiagnosticEvent::normal(
        ShellDiagnosticEventInput {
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
    component: ShellDiagnosticComponent,
    stage: ShellDiagnosticStage,
    adapter: ShellDiagnosticAdapter,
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
    component: ShellDiagnosticComponent,
    stage: ShellDiagnosticStage,
    adapter: ShellDiagnosticAdapter,
    error_class: ShellDiagnosticErrorClass,
    elapsed_ms: u64,
) {
    enqueue_diagnostic_event(ShellDiagnosticEvent::failure(
        ShellDiagnosticEventInput {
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
fn enqueue_diagnostic_event(event: ShellDiagnosticEvent) {
    if let Some(sender) = DIAGNOSTIC_SENDER.get() {
        let _ = sender.try_send(event);
    }
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
fn diagnostic_sender() -> Option<&'static mpsc::SyncSender<ShellDiagnosticEvent>> {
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
fn write_shell_event(event: ShellDiagnosticEvent) {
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
fn current_diagnostic_process() -> ShellDiagnosticProcess {
    ShellDiagnosticProcess {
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
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn timeout_event_is_fixed_field_and_has_no_error_text() {
        let error = ShellError::Render(RenderError::ReadbackTimeout {
            timeout: Duration::from_secs(2),
        });
        let event = ShellDiagnosticEvent::failure(
            ShellDiagnosticEventInput {
                component: ShellDiagnosticComponent::Preview,
                stage: ShellDiagnosticStage::Render,
                adapter: ShellDiagnosticAdapter::Fallback,
                elapsed_ms: 2000,
            },
            error_class_for_shell_error(&error),
            ShellDiagnosticProcess {
                timestamp_unix_ms: 1,
                process_id: 2,
            },
        );
        assert_eq!(
            event.json_line(),
            "{\"timestamp_unix_ms\":1,\"pid\":2,\"component\":\"preview\",\"process_role\":\"preview_host\",\"stage\":\"render\",\"outcome\":\"failed\",\"adapter\":\"fallback\",\"error_class\":\"deadline\",\"elapsed_ms\":2000}\n"
        );
    }

    #[test]
    fn bounded_diagnostic_log_preserves_existing_data_when_next_event_does_not_fit() {
        let root = std::env::temp_dir().join(format!(
            "occluview-shell-diagnostics-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        ));
        std::fs::create_dir_all(&root).expect("temporary diagnostic directory");
        let log = root.join("shell-events.jsonl");
        let seed_len = usize::try_from(MAX_DIAGNOSTIC_LOG_BYTES)
            .expect("diagnostic log ceiling fits in usize")
            - 1;
        std::fs::write(&log, vec![b'x'; seed_len]).expect("seed bounded diagnostic log");
        let event = ShellDiagnosticEvent::normal(
            ShellDiagnosticEventInput {
                component: ShellDiagnosticComponent::Thumbnail,
                stage: ShellDiagnosticStage::ComReturn,
                adapter: ShellDiagnosticAdapter::NotObserved,
                elapsed_ms: 1,
            },
            ShellDiagnosticOutcome::Completed,
            ShellDiagnosticProcess {
                timestamp_unix_ms: 1,
                process_id: 2,
            },
        );

        append_diagnostic_line(&log, &event.json_line()).expect("full log is a no-op");

        let contents = std::fs::read(&log).expect("read bounded diagnostic log");
        assert_eq!(contents, vec![b'x'; seed_len]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn diagnostics_stay_disabled_without_an_explicit_dword_one() {
        assert!(!diagnostic_switch_enabled(None));
        assert!(!diagnostic_switch_enabled(Some(0)));
        assert!(diagnostic_switch_enabled(Some(1)));
    }

    fn temporary_log(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "occluview-shell-diagnostics-{}-{}-{}",
            std::process::id(),
            label,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        ));
        let log = root.join("shell-events.jsonl");
        (root, log)
    }

    #[test]
    fn append_accepts_a_line_that_exactly_fills_the_cap() {
        let (root, log) = temporary_log("cap_fill");
        let line_len = usize::try_from(MAX_DIAGNOSTIC_LOG_BYTES)
            .expect("diagnostic log ceiling fits in usize");
        let line = format!("{}\n", "y".repeat(line_len - 1));

        append_diagnostic_line(&log, &line).expect("line at the cap is appended");

        assert_eq!(
            std::fs::read(&log).expect("read full diagnostic log"),
            line.as_bytes()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn append_drops_a_line_larger_than_the_cap_without_creating_the_log() {
        let (root, log) = temporary_log("cap_overflow");
        let line_len = usize::try_from(MAX_DIAGNOSTIC_LOG_BYTES)
            .expect("diagnostic log ceiling fits in usize");
        let line = "z".repeat(line_len + 1);

        append_diagnostic_line(&log, &line).expect("oversized line is dropped");

        assert!(!log.exists(), "an oversized line must not create the log");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn error_class_separates_deadline_renderer_format_and_platform_errors() {
        let cases = [
            (
                ShellError::Render(RenderError::ReadbackTimeout {
                    timeout: Duration::from_secs(1),
                }),
                ShellDiagnosticErrorClass::Deadline,
            ),
            (
                ShellError::Render(RenderError::NoAdapter),
                ShellDiagnosticErrorClass::Renderer,
            ),
            (
                ShellError::Format(occluview_formats::FormatError::Unsupported {
                    extension: "xyz".to_string(),
                }),
                ShellDiagnosticErrorClass::Format,
            ),
            (
                ShellError::Platform("the shell call failed".to_string()),
                ShellDiagnosticErrorClass::Windows,
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error_class_for_shell_error(&error), expected);
        }
    }

    #[test]
    fn diagnostic_events_keep_a_fixed_privacy_safe_shape() {
        let event = ShellDiagnosticEvent::normal(
            ShellDiagnosticEventInput {
                component: ShellDiagnosticComponent::Preview,
                stage: ShellDiagnosticStage::BitmapPublish,
                adapter: ShellDiagnosticAdapter::Hardware,
                elapsed_ms: 18,
            },
            ShellDiagnosticOutcome::Completed,
            ShellDiagnosticProcess {
                timestamp_unix_ms: 1_725_000_001,
                process_id: 42,
            },
        )
        .json_line();
        let parsed: serde_json::Value =
            serde_json::from_str(&event).expect("diagnostic JSON parses");

        for (field, expected) in [
            ("component", "preview"),
            ("stage", "bitmap_publish"),
            ("outcome", "completed"),
            ("adapter", "hardware"),
        ] {
            assert_eq!(parsed[field], expected);
        }
        assert_eq!(parsed["elapsed_ms"], 18);
        for field in ["path", "filename", "driver", "error"] {
            assert!(parsed.get(field).is_none(), "diagnostics omit {field}");
        }
    }
}
