//! Opt-in JSONL lifecycle log for the Windows shell hosts, gated by a registry DWORD.
//! Keys and enum strings are the schema; scan names, paths, mesh data and error text are never written.
#![cfg_attr(all(windows, feature = "diagnostic-logs"), allow(unsafe_code))]
// Test builds compile this module on every host; the shell hosts are Windows-only.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use occluview_render::RenderError;

use crate::ShellError;

/// Diagnostic log size limit in bytes, checked before each append.
const MAX_DIAGNOSTIC_LOG_BYTES: u64 = 64 * 1024;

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
    const fn new(
        input: EventInput,
        outcome: Outcome,
        error_class: ErrorClass,
        process: ProcessContext,
    ) -> Self {
        Self {
            timestamp_unix_ms: process.timestamp_unix_ms,
            process_id: process.process_id,
            component: input.component,
            stage: input.stage,
            outcome,
            adapter: input.adapter,
            error_class,
            elapsed_ms: input.elapsed_ms,
        }
    }

    const fn without_error(input: EventInput, outcome: Outcome, process: ProcessContext) -> Self {
        Self::new(input, outcome, ErrorClass::None, process)
    }

    const fn failure(input: EventInput, error_class: ErrorClass, process: ProcessContext) -> Self {
        Self::new(input, Outcome::Failed, error_class, process)
    }

    /// One JSON object in fixed field order, terminated by `\n`.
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

/// Classify an error for the log; the message is never recorded, and `ShellError::Platform` covers file and preview-state failures too.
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

/// Milliseconds elapsed since `started`, saturating at `u64::MAX`.
#[cfg_attr(not(all(windows, feature = "diagnostic-logs")), allow(dead_code))]
pub(crate) fn elapsed_ms_since(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Append one line up to the ceiling; a full file and an oversize line are no-ops.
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

const fn diagnostic_switch_enabled(value: Option<u32>) -> bool {
    matches!(value, Some(1))
}

#[cfg(all(windows, feature = "diagnostic-logs"))]
mod windows_log;

#[cfg(all(windows, feature = "diagnostic-logs"))]
pub(crate) use windows_log::{
    prepare_writer, record_event, record_shell_error, record_shell_failure,
};

#[cfg(test)]
mod tests;
