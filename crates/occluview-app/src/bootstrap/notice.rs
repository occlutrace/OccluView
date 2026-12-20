//! Fatal-startup notice dialogs for Windows and macOS.

#![cfg_attr(
    windows,
    allow(
        unsafe_code,
        reason = "Windows message boxes are the only unsafe calls here."
    )
)]

use std::path::Path;
#[cfg(not(windows))]
use std::time::Instant;

use super::StartupText;

/// Poll interval while waiting for the fatal notice to close, in milliseconds.
#[cfg(not(windows))]
const NOTICE_POLL_INTERVAL_MS: u64 = 50;

pub(super) fn show_fatal_notice(report_path: Option<&Path>, details: &str, text: &StartupText) {
    #[cfg(windows)]
    {
        show_fatal_message_box(report_path, details, text);
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let report = report_path.map(|path| path.display().to_string());
        tracing::error!(
            report = report.as_deref().unwrap_or("none"),
            details,
            "OccluView could not continue"
        );
        let body = fatal_report_body(text, report_path);
        notify_desktop(&text.fatal_title, &body, "critical");
    }

    #[cfg(target_os = "macos")]
    {
        let report = report_path.map(|path| path.display().to_string());
        tracing::error!(
            report = report.as_deref().unwrap_or("none"),
            details,
            "OccluView could not continue"
        );
        let body = fatal_report_body(text, report_path);
        notify_macos_dialog(&text.fatal_title, &body);
    }
}

pub(super) fn show_diagnostics_message(report_path: Option<&Path>, text: &StartupText) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};
        use windows::core::HSTRING;

        let message = match report_path {
            None => text.diagnostics_none.clone(),
            Some(path) => format!("{}\n{}", text.diagnostics_saved, path.display()),
        };
        let title = HSTRING::from(text.diagnostics_title.as_str());
        let message = HSTRING::from(message);
        // SAFETY: HSTRINGs are live NUL-terminated wide strings; null owner has no parent.
        unsafe {
            MessageBoxW(None, &message, &title, MB_OK | MB_ICONINFORMATION);
        }
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let report = report_path.map(|path| path.display().to_string());
        tracing::info!(
            report = report.as_deref().unwrap_or("none"),
            "graphics diagnostics written"
        );
        let body = notice_report_body(text, report_path);
        notify_desktop(&text.diagnostics_title, &body, "normal");
    }

    #[cfg(target_os = "macos")]
    {
        let report = report_path.map(|path| path.display().to_string());
        tracing::info!(
            report = report.as_deref().unwrap_or("none"),
            "graphics diagnostics written"
        );
        let body = notice_report_body(text, report_path);
        notify_macos_dialog(&text.diagnostics_title, &body);
    }
}

#[cfg(not(windows))]
fn notice_report_body(text: &StartupText, report_path: Option<&Path>) -> String {
    match report_path {
        Some(path) => format!("{} {}", text.diagnostic_report_label, path.display()),
        None => text.diagnostics_none.clone(),
    }
}

#[cfg(not(windows))]
fn fatal_report_body(text: &StartupText, report_path: Option<&Path>) -> String {
    match report_path {
        Some(path) => format!("{}\n{}", text.fatal_report_saved, path.display()),
        None => text.fatal_report_none.clone(),
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn try_notification_channel(channel: &str, title: &str, body: &str, urgency: &str) -> bool {
    let Some((program, args)) = notification_command(channel, title, body, urgency) else {
        return false;
    };
    match run_notification(&program, &args) {
        Ok(true) => notice_delivered(channel),
        Ok(false) => notice_not_accepted(channel),
        Err(error) => notice_run_failed(channel, &error),
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn notice_delivered(channel: &str) -> bool {
    tracing::info!(channel, "startup notice shown to the operator");
    true
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn notice_not_accepted(channel: &str) -> bool {
    tracing::warn!(channel, "the desktop did not accept the notice");
    false
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn notice_run_failed(channel: &str, error: &std::io::Error) -> bool {
    tracing::warn!(channel, %error, "the notice program could not be run");
    false
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn notify_desktop(title: &str, body: &str, urgency: &str) -> &'static str {
    for channel in NOTIFICATION_CHANNELS {
        if try_notification_channel(channel, title, body, urgency) {
            return channel;
        }
    }
    tracing::error!(
        "no desktop notification channel delivered the notice; the report path is the only operator-visible signal"
    );
    "none"
}

#[cfg(target_os = "macos")]
const MACOS_DIALOG_SCRIPT: &str = r#"on run argv
    display dialog (item 2 of argv) with title (item 1 of argv) buttons {"OK"} default button 1
end run"#;

#[cfg(target_os = "macos")]
pub(super) fn macos_dialog_command(title: &str, body: &str) -> Vec<String> {
    vec![
        "-e".to_string(),
        MACOS_DIALOG_SCRIPT.to_string(),
        "--".to_string(),
        title.to_string(),
        body.to_string(),
    ]
}

#[cfg(target_os = "macos")]
fn notify_macos_dialog(title: &str, body: &str) {
    let args = macos_dialog_command(title, body);
    match run_notification("osascript", &args) {
        Ok(true) => tracing::info!(
            channel = "osascript",
            "startup notice shown to the operator"
        ),
        Ok(false) => tracing::warn!(channel = "osascript", "macOS did not accept the notice"),
        Err(error) => {
            tracing::warn!(channel = "osascript", %error, "native macOS dialog could not be run");
        }
    }
}

/// Runs a notification program within `NOTIFICATION_DISMISS_WAIT`; `true` means
/// success or still showing.
#[cfg(not(windows))]
pub(super) fn run_notification(program: &str, args: &[String]) -> std::io::Result<bool> {
    let mut child = std::process::Command::new(program).args(args).spawn()?;
    let deadline = Instant::now() + NOTIFICATION_DISMISS_WAIT;
    loop {
        match child.try_wait()? {
            Some(status) => return Ok(status.success()),
            None if Instant::now() >= deadline => {
                tracing::warn!(
                    program,
                    "the notice is still open; leaving it on screen and continuing to exit"
                );
                return Ok(true);
            }
            None => std::thread::sleep(std::time::Duration::from_millis(NOTICE_POLL_INTERVAL_MS)),
        }
    }
}

#[cfg(not(windows))]
pub(super) const NOTIFICATION_DISMISS_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(all(not(windows), not(target_os = "macos")))]
pub(super) const NOTIFICATION_CHANNELS: [&str; 4] =
    ["notify-send", "zenity", "kdialog", "xmessage"];

#[cfg(all(not(windows), not(target_os = "macos")))]
pub(super) fn notification_command(
    channel: &str,
    title: &str,
    body: &str,
    urgency: &str,
) -> Option<(String, Vec<String>)> {
    match channel {
        "notify-send" => Some((
            "notify-send".to_string(),
            vec![
                format!("--urgency={urgency}"),
                title.to_string(),
                body.to_string(),
            ],
        )),
        "zenity" => Some((
            "zenity".to_string(),
            vec![
                "--error".to_string(),
                "--title".to_string(),
                title.to_string(),
                "--text".to_string(),
                body.to_string(),
            ],
        )),
        "kdialog" => Some((
            "kdialog".to_string(),
            vec![
                "--error".to_string(),
                body.to_string(),
                "--title".to_string(),
                title.to_string(),
            ],
        )),
        "xmessage" => Some((
            "xmessage".to_string(),
            vec![
                "-center".to_string(),
                "-title".to_string(),
                title.to_string(),
                body.to_string(),
            ],
        )),
        _ => None,
    }
}

#[cfg(windows)]
fn show_fatal_message_box(report_path: Option<&Path>, details: &str, text: &StartupText) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;

    let message = if let Some(path) = report_path {
        format!(
            "{}\n\n{}\n{}\n\n{}",
            text.fatal_heading,
            text.fatal_report_saved,
            path.display(),
            details
        )
    } else {
        format!(
            "{}\n\n{}\n\n{details}",
            text.fatal_heading, text.fatal_report_none
        )
    };
    let title = HSTRING::from(text.fatal_title.as_str());
    let message = HSTRING::from(message);
    // SAFETY: HSTRINGs are live NUL-terminated wide strings; null owner has no parent.
    unsafe {
        MessageBoxW(None, &message, &title, MB_OK | MB_ICONERROR);
    }
}
