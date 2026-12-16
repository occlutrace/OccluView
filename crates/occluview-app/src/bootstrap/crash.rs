//! Crash reports and startup-boundary journal helpers.

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::desktop::app_paths;

pub(super) const CRASH_LOG_CAPACITY: usize = 50;

/// Startup boundaries kept in `startup-journal.log` (metadata only, no paths).
const STARTUP_JOURNAL_CAPACITY: usize = 64;

/// Journal size above which it is trimmed to the last `STARTUP_JOURNAL_CAPACITY` lines.
const STARTUP_JOURNAL_MAX_BYTES: u64 = 64 * 1024;

const STARTUP_JOURNAL_FILE: &str = "startup-journal.log";

const SCENE_LOAD_LOG_ENV: &str = "OCCLUVIEW_SCENE_LOAD_LOG";

/// Write a report with `create_new`, so a failure cannot overwrite an earlier report.
pub(super) fn write_report(kind: &str, details: &str) -> Option<PathBuf> {
    let stamp_nanos = unix_timestamp_nanos();
    let pid = std::process::id();
    let report = format!(
        "{details}\n{}\n{}\nBuild: {}\n",
        recent_startup_stages(),
        recent_log_lines(),
        env!("CARGO_PKG_VERSION"),
    );
    for dir in crash_report_dirs() {
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        for attempt in 0..16 {
            let path = dir.join(report_file_name(kind, stamp_nanos, pid, attempt));
            let mut file = match OpenOptions::new().create_new(true).write(true).open(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => break,
            };
            if file.write_all(report.as_bytes()).is_ok() {
                // Best effort; the report bytes already reached the file.
                let _ = file.sync_all();
                return Some(path);
            }
            // Best-effort cleanup of the partially written report file.
            let _ = std::fs::remove_file(path);
            break;
        }
    }
    None
}

fn diagnostic_token(value: &str, fallback: &str) -> String {
    let filtered: String = value
        .chars()
        .filter(|character| {
            character.is_ascii_alphanumeric() || *character == '-' || *character == '_'
        })
        .collect();
    if filtered.is_empty() {
        fallback.to_owned()
    } else {
        filtered
    }
}

pub(super) fn report_file_name(kind: &str, stamp_nanos: u128, pid: u32, attempt: u32) -> String {
    let safe_kind = diagnostic_token(kind, "report");
    format!("occluview-{safe_kind}-{stamp_nanos}-{pid}-{attempt}.txt")
}

fn startup_journal_path() -> Option<PathBuf> {
    app_paths::app_state_dir().map(|base| base.join(STARTUP_JOURNAL_FILE))
}

fn startup_journal_paths() -> Vec<PathBuf> {
    startup_journal_paths_from(
        startup_journal_path(),
        std::env::temp_dir()
            .join("OccluView")
            .join(STARTUP_JOURNAL_FILE),
    )
}

pub(super) fn startup_journal_paths_from(
    primary: Option<PathBuf>,
    fallback: PathBuf,
) -> Vec<PathBuf> {
    let mut paths = Vec::with_capacity(2);
    if let Some(primary) = primary {
        paths.push(primary);
    }
    if !paths.contains(&fallback) {
        paths.push(fallback);
    }
    paths
}

pub(super) fn startup_stage_line(stage: &str, stamp_nanos: u128, pid: u32) -> String {
    let safe_stage = diagnostic_token(stage, "unknown");
    format!("{stamp_nanos} pid={pid} stage={safe_stage}")
}

/// Record the last reached startup boundary in startup-journal.log (metadata only).
pub(super) fn append_startup_stage(stage: &str) {
    let line = startup_stage_line(stage, unix_timestamp_nanos(), std::process::id());
    for path in startup_journal_paths() {
        if append_journal_line(&path, &line).is_ok() {
            trim_startup_journal(&path);
            return;
        }
    }
}

pub(super) fn append_journal_line(path: &Path, line: &str) -> std::io::Result<()> {
    if is_symlink(path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "startup journal path is a symlink",
        ));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

fn trim_startup_journal(path: &Path) {
    if is_symlink(path) {
        return;
    }
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if metadata.len() <= STARTUP_JOURNAL_MAX_BYTES {
        return;
    }
    let Ok(contents) = std::fs::read_to_string(path) else {
        return;
    };
    let lines: Vec<&str> = contents.lines().collect();
    let first = lines.len().saturating_sub(STARTUP_JOURNAL_CAPACITY);
    let kept = lines[first..].join("\n");
    let kept = if kept.is_empty() {
        kept
    } else {
        format!("{kept}\n")
    };
    // Best-effort trim; a later append retries the journal trim.
    let _ = std::fs::write(path, kept);
}

fn recent_startup_stages() -> String {
    for path in startup_journal_paths() {
        let Ok(contents) = std::fs::read_to_string(path) else {
            continue;
        };
        let mut lines: Vec<&str> = contents
            .lines()
            .rev()
            .take(STARTUP_JOURNAL_CAPACITY)
            .collect();
        if lines.is_empty() {
            continue;
        }
        lines.reverse();
        return format!(
            "\nRecent startup stages (oldest first):\n{}\n",
            lines.join("\n")
        );
    }
    String::new()
}

fn unix_timestamp_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos())
}

fn crash_log() -> &'static Mutex<VecDeque<String>> {
    static LOG: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
    LOG.get_or_init(|| Mutex::new(VecDeque::with_capacity(CRASH_LOG_CAPACITY)))
}

#[cfg(test)]
pub(super) fn lock_crash_log_for_test() -> std::sync::MutexGuard<'static, ()> {
    static TEST_LOCK: Mutex<()> = Mutex::new(());
    TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn seconds_since_first_log_event() -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

pub(super) fn evict_and_push(ring: &mut VecDeque<String>, line: String) {
    if ring.len() >= CRASH_LOG_CAPACITY {
        ring.pop_front();
    }
    ring.push_back(line);
}

pub(super) fn push_crash_log_line(line: String) {
    if let Ok(mut ring) = crash_log().lock() {
        evict_and_push(&mut ring, line);
    }
}

/// Ring contents for a crash report; `try_lock` avoids deadlocking a panic that holds the lock.
pub(super) fn recent_log_lines() -> String {
    match crash_log().try_lock() {
        Ok(ring) if !ring.is_empty() => {
            let mut out = String::from("\nRecent log (oldest first):\n");
            for line in ring.iter() {
                out.push_str(line);
                out.push('\n');
            }
            out
        }
        _ => String::new(),
    }
}

pub(super) struct CrashLogLayer;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for CrashLogLayer {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let meta = event.metadata();
        let mut visitor = CrashLogVisitor::default();
        event.record(&mut visitor);
        push_crash_log_line(format!(
            "[{:9.3}s] {:>5} {}:{}",
            seconds_since_first_log_event(),
            meta.level(),
            meta.target(),
            visitor.text
        ));
    }
}

#[derive(Default)]
struct CrashLogVisitor {
    text: String,
    message: Option<String>,
    path_count: Option<String>,
}

/// Field values that look like a path are masked before they reach the ring.
fn is_path_shaped(rendered: &str) -> bool {
    let value = rendered.trim_matches('"');
    value.contains('/') || value.contains('\\')
}

fn is_path_field_name(name: &str) -> bool {
    matches!(
        name,
        "path"
            | "file"
            | "file_name"
            | "filename"
            | "file_path"
            | "filepath"
            | "dir"
            | "directory"
            | "folder"
            | "scan"
            | "scan_path"
            | "patient"
            | "patient_name"
            | "case_path"
    )
}

impl tracing::field::Visit for CrashLogVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write as _;
        if field.name() == "message" {
            let rendered = format!("{value:?}");
            self.message = Some(rendered.trim_matches('"').to_owned());
            // String formatting cannot fail.
            let _ = write!(self.text, " {rendered}");
            return;
        }
        let rendered = format!("{value:?}");
        if field.name() == "path_count" {
            self.path_count = Some(rendered.clone());
        }
        if is_path_field_name(field.name()) || is_path_shaped(&rendered) {
            // String formatting cannot fail.
            let _ = write!(self.text, " {}=<redacted>", field.name());
        } else {
            // String formatting cannot fail.
            let _ = write!(self.text, " {}={rendered}", field.name());
        }
    }
}

pub(super) struct SceneLoadLogLayer {
    file: Option<Mutex<std::fs::File>>,
}

impl SceneLoadLogLayer {
    pub(super) fn from_environment() -> Self {
        let file = std::env::var_os(SCENE_LOAD_LOG_ENV).and_then(|path| {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(path)
                .ok()
        });
        Self {
            file: file.map(Mutex::new),
        }
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for SceneLoadLogLayer {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let Some(file) = self.file.as_ref() else {
            return;
        };
        let mut visitor = CrashLogVisitor::default();
        event.record(&mut visitor);
        if visitor.message.as_deref() != Some("scene load completed") {
            return;
        }
        let Some(path_count) = visitor.path_count else {
            return;
        };
        let Ok(mut guard) = file.lock() else {
            return;
        };
        let meta = event.metadata();
        let line = format!(
            "[{:9.3}s] {:>5} {}: scene load completed path_count={path_count}",
            seconds_since_first_log_event(),
            meta.level(),
            meta.target()
        );
        // Best-effort scene-load log write; tracing must not fail on disk errors.
        let _ = writeln!(&mut *guard, "{line}");
    }
}

fn crash_report_dir() -> Option<PathBuf> {
    app_paths::app_state_dir().map(|base| base.join("crashes"))
}

fn crash_report_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(2);
    if let Some(primary) = crash_report_dir() {
        dirs.push(primary);
    }
    let fallback = std::env::temp_dir().join("OccluView").join("crashes");
    if !dirs.contains(&fallback) {
        dirs.push(fallback);
    }
    dirs
}
