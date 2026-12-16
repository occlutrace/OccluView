//! Tests for diagnostic event shapes, opt-in gating, and bounded JSONL log appends.

use std::time::Duration;

use super::*;

#[test]
fn timeout_event_is_fixed_field_and_has_no_error_text() {
    let error = ShellError::Render(RenderError::ReadbackTimeout {
        timeout: Duration::from_secs(2),
    });
    let event = Event::failure(
        EventInput {
            component: Component::Preview,
            stage: Stage::Render,
            adapter: Adapter::Fallback,
            elapsed_ms: 2000,
        },
        error_class_for_shell_error(&error),
        ProcessContext {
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
    let (root, log) = temporary_log("next_event_does_not_fit");
    std::fs::create_dir_all(&root).expect("temporary diagnostic directory");
    let seed_len = usize::try_from(MAX_DIAGNOSTIC_LOG_BYTES)
        .expect("diagnostic log ceiling fits in usize")
        - 1;
    std::fs::write(&log, vec![b'x'; seed_len]).expect("seed bounded diagnostic log");
    let event = Event::without_error(
        EventInput {
            component: Component::Thumbnail,
            stage: Stage::ComReturn,
            adapter: Adapter::NotObserved,
            elapsed_ms: 1,
        },
        Outcome::Completed,
        ProcessContext {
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
    assert!(!diagnostic_switch_enabled(Some(2)));
}

#[test]
fn schema_strings_stay_compatible_with_existing_log_readers() {
    for (component, name, role) in [
        (Component::Preview, "preview", "preview_host"),
        (Component::Thumbnail, "thumbnail", "thumbnail_surrogate"),
    ] {
        assert_eq!(component.as_str(), name);
        assert_eq!(component.process_role(), role);
    }
    for (stage, name) in [
        (Stage::Activation, "activation"),
        (Stage::SceneLoad, "scene_load"),
        (Stage::Adapter, "adapter"),
        (Stage::Render, "render"),
        (Stage::BitmapPublish, "bitmap_publish"),
        (Stage::ComReturn, "com_return"),
    ] {
        assert_eq!(stage.as_str(), name);
    }
    for (outcome, name) in [
        (Outcome::Started, "started"),
        (Outcome::Completed, "completed"),
        (Outcome::Failed, "failed"),
    ] {
        assert_eq!(outcome.as_str(), name);
    }
    for (adapter, name) in [
        (Adapter::NotObserved, "not_observed"),
        (Adapter::Hardware, "hardware"),
        (Adapter::Fallback, "fallback"),
    ] {
        assert_eq!(adapter.as_str(), name);
    }
    for (class, name) in [
        (ErrorClass::None, "none"),
        (ErrorClass::Deadline, "deadline"),
        (ErrorClass::Renderer, "renderer"),
        (ErrorClass::Format, "format"),
        (ErrorClass::Windows, "windows"),
        (ErrorClass::Transient, "transient"),
    ] {
        assert_eq!(class.as_str(), name);
    }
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
    let line_len =
        usize::try_from(MAX_DIAGNOSTIC_LOG_BYTES).expect("diagnostic log ceiling fits in usize");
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
    let line_len =
        usize::try_from(MAX_DIAGNOSTIC_LOG_BYTES).expect("diagnostic log ceiling fits in usize");
    let line = "z".repeat(line_len + 1);

    append_diagnostic_line(&log, &line).expect("oversized line is dropped");

    assert!(!log.exists(), "an oversized line must not create the log");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn append_keeps_existing_lines_when_the_file_has_room() {
    let (root, log) = temporary_log("keep_existing");
    std::fs::create_dir_all(&root).expect("temporary diagnostic directory");
    std::fs::write(&log, "first\n").expect("seed diagnostic log");
    let event = Event::without_error(
        EventInput {
            component: Component::Preview,
            stage: Stage::Render,
            adapter: Adapter::Hardware,
            elapsed_ms: 3,
        },
        Outcome::Completed,
        ProcessContext {
            timestamp_unix_ms: 1,
            process_id: 2,
        },
    );

    append_diagnostic_line(&log, &event.json_line()).expect("line with room is appended");

    assert_eq!(
        std::fs::read(&log).expect("read appended diagnostic log"),
        format!("first\n{}", event.json_line()).into_bytes()
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn append_rejects_a_line_when_the_file_is_already_at_the_cap() {
    let (root, log) = temporary_log("at_cap");
    std::fs::create_dir_all(&root).expect("temporary diagnostic directory");
    let cap_len =
        usize::try_from(MAX_DIAGNOSTIC_LOG_BYTES).expect("diagnostic log ceiling fits in usize");
    let seed = vec![b'c'; cap_len];
    std::fs::write(&log, &seed).expect("seed full diagnostic log");

    append_diagnostic_line(&log, "x").expect("full log is a no-op");

    assert_eq!(std::fs::read(&log).expect("read full diagnostic log"), seed);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn error_class_separates_deadline_renderer_format_and_platform_errors() {
    let cases = [
        (
            ShellError::Render(RenderError::ReadbackTimeout {
                timeout: Duration::from_secs(1),
            }),
            ErrorClass::Deadline,
        ),
        (
            ShellError::Render(RenderError::NoAdapter),
            ErrorClass::Renderer,
        ),
        (
            ShellError::Format(occluview_formats::FormatError::Unsupported {
                extension: "xyz".to_string(),
            }),
            ErrorClass::Format,
        ),
        (
            ShellError::Platform("the shell call failed".to_string()),
            ErrorClass::Windows,
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error_class_for_shell_error(&error), expected);
    }
}

#[test]
fn diagnostic_events_keep_a_fixed_privacy_safe_shape() {
    let event = Event::without_error(
        EventInput {
            component: Component::Preview,
            stage: Stage::BitmapPublish,
            adapter: Adapter::Hardware,
            elapsed_ms: 18,
        },
        Outcome::Completed,
        ProcessContext {
            timestamp_unix_ms: 1_725_000_001,
            process_id: 42,
        },
    )
    .json_line();
    let parsed: serde_json::Value = serde_json::from_str(&event).expect("diagnostic JSON parses");
    let mut keys: Vec<&str> = parsed
        .as_object()
        .expect("diagnostic event is a JSON object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "adapter",
            "component",
            "elapsed_ms",
            "error_class",
            "outcome",
            "pid",
            "process_role",
            "stage",
            "timestamp_unix_ms",
        ],
        "diagnostic events carry only the fixed schema fields"
    );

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
