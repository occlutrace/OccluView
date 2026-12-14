#![cfg_attr(windows, allow(unsafe_code))]
// Windows message boxes are the only unsafe calls here.

use std::path::Path;
#[cfg(not(windows))]
use std::time::Instant;

pub(super) fn show_fatal_notice(report_path: Option<&Path>, details: &str) {
    #[cfg(windows)]
    {
        show_fatal_message_box(report_path, details);
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        // No console on a desktop launch: the notification carries the report path.
        let report =
            report_path.map_or_else(|| "none".to_owned(), |path| path.display().to_string());
        tracing::error!(report, details, "OccluView could not continue");
        notify_desktop("OccluView could not start", &report, "critical");
    }

    #[cfg(target_os = "macos")]
    {
        let report =
            report_path.map_or_else(|| "none".to_owned(), |path| path.display().to_string());
        tracing::error!(report, details, "OccluView could not continue");
        notify_macos_dialog("OccluView could not start", &report);
    }
}

pub(super) fn show_diagnostics_message(report_path: Option<&Path>) {
    // The no-file state is the machine-readable "none" sentinel.
    let report = report_path.map_or_else(|| "none".to_owned(), |path| path.display().to_string());

    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

        let message = if report == "none" {
            "No diagnostic report could be written.".to_string()
        } else {
            format!("Graphics diagnostics were saved as:\n{report}")
        };
        let title = HSTRING::from("OccluView graphics diagnostics");
        let message = HSTRING::from(message);
        // SAFETY: both HSTRINGs are live NUL-terminated wide strings; a null owner has no parent.
        unsafe {
            MessageBoxW(None, &message, &title, MB_OK | MB_ICONINFORMATION);
        }
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        tracing::info!(report, "graphics diagnostics written");
        notify_desktop("OccluView graphics diagnostics", &report, "normal");
    }

    #[cfg(target_os = "macos")]
    {
        tracing::info!(report, "graphics diagnostics written");
        notify_macos_dialog("OccluView graphics diagnostics", &report);
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn notify_desktop(title: &str, report: &str, urgency: &str) -> &'static str {
    let body = format!("Diagnostic report: {report}");
    for channel in NOTIFICATION_CHANNELS {
        let Some((program, args)) = notification_command(channel, title, &body, urgency) else {
            continue;
        };
        match run_notification(&program, &args) {
            Ok(true) => {
                tracing::info!(channel, "startup notice shown to the operator");
                return channel;
            }
            Ok(false) => {
                tracing::warn!(channel, "the desktop did not accept the notice");
            }
            Err(error) => {
                tracing::warn!(channel, %error, "the notice program could not be run");
            }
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

/// Build a native `AppleScript` dialog command without interpolating content into script source.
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
fn notify_macos_dialog(title: &str, report: &str) {
    let body = format!("Diagnostic report: {report}");
    let args = macos_dialog_command(title, &body);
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

/// Run one notification program and wait, bounded by `NOTIFICATION_DISMISS_WAIT`;
/// `true` means success or still showing at the deadline.
#[cfg(not(windows))]
pub(super) fn run_notification(program: &str, args: &[String]) -> std::io::Result<bool> {
    let mut child = std::process::Command::new(program).args(args).spawn()?;
    let deadline = Instant::now() + NOTIFICATION_DISMISS_WAIT;
    loop {
        match child.try_wait()? {
            Some(status) => return Ok(status.success()),
            None if Instant::now() >= deadline => {
                // The dialog is on screen; do not block exit on a click that may never come.
                tracing::warn!(
                    program,
                    "the notice is still open; leaving it on screen and continuing to exit"
                );
                return Ok(true);
            }
            None => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
}

/// How long a fatal-startup notice may keep the process alive.
#[cfg(not(windows))]
pub(super) const NOTIFICATION_DISMISS_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(all(not(windows), not(target_os = "macos")))]
pub(super) const NOTIFICATION_CHANNELS: [&str; 4] =
    ["notify-send", "zenity", "kdialog", "xmessage"];

/// Command line for one notification channel, `None` for an unknown name.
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
fn show_fatal_message_box(report_path: Option<&Path>, details: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let message = if let Some(path) = report_path {
        format!(
            "OccluView could not continue.\n\nA crash report was saved to:\n{}\n\n{}",
            path.display(),
            details
        )
    } else {
        format!("OccluView could not continue.\n\n{details}")
    };
    let title = HSTRING::from("OccluView 3D Viewer");
    let message = HSTRING::from(message);
    // SAFETY: both HSTRINGs are live NUL-terminated wide strings; a null owner has no parent.
    unsafe {
        MessageBoxW(None, &message, &title, MB_OK | MB_ICONERROR);
    }
}
