use super::*;

#[test]
fn report_names_are_unique_even_when_failures_share_a_clock_tick() {
    let first = report_file_name("startup-failure", 42, 7, 0);
    let second = report_file_name("startup-failure", 42, 7, 1);
    assert_ne!(first, second);
    assert!(first.ends_with("-0.txt"));
    assert!(second.ends_with("-1.txt"));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_dialog_keeps_report_content_out_of_osascript_source() {
    let title = "Title'; do shell script 'false";
    let body = "Report path: /tmp/scan'; display dialog 'injected";
    let args = macos_dialog_command(title, body);

    assert_eq!(args[0], "-e");
    assert!(args[1].contains("display dialog"));
    assert!(!args[1].contains(title));
    assert!(!args[1].contains(body));
    assert_eq!(args[3], title);
    assert_eq!(args[4], body);
}

#[cfg(all(not(windows), not(target_os = "macos")))]
#[test]
fn every_desktop_notification_channel_builds_a_usable_command() {
    for channel in NOTIFICATION_CHANNELS {
        let (program, args) = notification_command(channel, "Title", "Body", "critical")
            .unwrap_or_else(|| panic!("{channel} must be a known channel"));
        assert_eq!(program, channel, "the channel name is the program name");
        assert!(
            args.iter().any(|arg| arg == "Title") && args.iter().any(|arg| arg == "Body"),
            "{channel} must carry both the title and the body: {args:?}"
        );
        assert!(
            args.iter().any(|arg| arg.contains("error")
                || arg.contains("critical")
                || channel == "xmessage"),
            "{channel} must present this as an error: {args:?}"
        );
    }
    assert_eq!(
        notification_command("unknown", "Title", "Body", "critical"),
        None,
        "an unknown channel must not be spawned"
    );
}

#[cfg(not(windows))]
#[test]
fn a_fatal_notice_cannot_block_the_failure_exit() {
    let started = Instant::now();
    let delivered = run_notification("sleep", &["30".to_string()])
        .expect("the notice program must be spawnable");
    let waited = started.elapsed();

    assert!(
        delivered,
        "a notice that is on screen has been delivered: the operator can still read it"
    );
    assert!(
        waited >= NOTIFICATION_DISMISS_WAIT,
        "the notice gets its full chance to be read, so a notification daemon round trip is not cut short"
    );
    assert!(
        waited < NOTIFICATION_DISMISS_WAIT + std::time::Duration::from_secs(5),
        "but the wait is bounded, because this path still owes the operator an exit status"
    );
}

#[cfg(not(windows))]
#[test]
fn startup_stage_lines_contain_only_diagnostic_metadata() {
    let line = startup_stage_line("graphics-init", 42, 7);
    assert_eq!(line, "42 pid=7 stage=graphics-init");
    assert!(!line.contains('/'));
}

#[test]
fn deferred_startup_notification_waits_for_the_follow_up_frame() {
    let mut gate = StartupNotificationGate::default();
    assert!(
        gate.request_follow_up_frame(),
        "the first UI pass must request the frame after the first paint"
    );
    assert!(
        !gate.request_follow_up_frame(),
        "the second UI pass runs after the first frame was painted"
    );
    assert!(!gate.request_follow_up_frame());
}

#[test]
fn crash_log_ring_keeps_only_the_most_recent_lines() {
    let mut ring = VecDeque::new();
    for i in 0..(CRASH_LOG_CAPACITY + 5) {
        evict_and_push(&mut ring, format!("line {i}"));
    }
    assert_eq!(
        ring.len(),
        CRASH_LOG_CAPACITY,
        "ring is bounded to its capacity"
    );
    assert_eq!(
        ring.front().map(String::as_str),
        Some("line 5"),
        "the five oldest lines are evicted"
    );
    assert_eq!(
        ring.back().map(String::as_str),
        Some(&format!("line {}", CRASH_LOG_CAPACITY + 4)[..]),
        "the newest line is retained"
    );
}

#[test]
fn crash_report_includes_recent_log_lines() {
    let _ring = lock_crash_log_for_test();
    push_crash_log_line("[    0.001s]  INFO occluview: booting".to_string());
    let report_tail = recent_log_lines();
    assert!(
        report_tail.contains("Recent log"),
        "crash report embeds the recent-log section"
    );
    assert!(
        report_tail.contains("booting"),
        "captured log lines reach the crash report"
    );
}

#[test]
fn the_window_loop_must_return_fatal_errors_instead_of_exiting_silently() {
    let options = native_options(&GraphicsPreflight::default(), "OccluView 3D Viewer");
    assert!(
        options.run_and_return,
        "a fatal startup failure must reach main_entry as an error, not exit 0"
    );
}

#[test]
fn a_crash_report_never_carries_a_scan_path() {
    let _ring = lock_crash_log_for_test();
    let secret_dir = "patients";
    let secret_stem = "surname-firstname-1980";
    let path = PathBuf::from(format!("/var/scans/{secret_dir}/{secret_stem}.stl"));

    let counted = 1usize;
    let formats = crate::file_extensions(std::slice::from_ref(&path));
    assert_eq!(
        formats,
        vec!["stl".to_string()],
        "the report records the format, which is the shape of the session"
    );

    push_crash_log_line(format!(
        "[    0.001s]  INFO occluview: OccluView starting file_count={counted} formats={formats:?}"
    ));
    let report_tail = recent_log_lines();
    let report = format!("{report_tail}\nBuild: {}\n", env!("CARGO_PKG_VERSION"));

    assert!(
        !report.contains(secret_stem),
        "a crash report must not carry the file name: it identifies the case"
    );
    assert!(
        !report.contains(secret_dir),
        "and it must not carry the directory either"
    );
    assert!(
        !report.contains(path.to_string_lossy().as_ref()),
        "nor the whole path"
    );
    assert!(
        report.contains("file_count=1") && report.contains("stl"),
        "while still saying how many files of which kind were opened"
    );
}

#[test]
fn a_path_shaped_field_never_reaches_the_crash_buffer() {
    let _ring = lock_crash_log_for_test();
    let _dispatch = crate::test_support::lock_tracing_dispatch();
    // Unique and separator-bearing, so the value is path-shaped.
    let secret = "patients/1980-surname-firstname/scan.stl";

    let subscriber = tracing_subscriber::registry().with(CrashLogLayer);
    tracing::subscriber::with_default(subscriber, || {
        tracing::warn!(path = %secret, "planted path field");
    });

    let buffer = recent_log_lines();
    assert!(
        !buffer.contains(secret),
        "a path-shaped field must not reach the crash buffer: {buffer}"
    );
    assert!(
        !buffer.contains("surname-firstname"),
        "the file name identifies the case and must be masked with the path: {buffer}"
    );
    assert!(
        buffer.contains("path=<redacted>"),
        "the masked field stays visible so the ring still reads: {buffer}"
    );
}

#[cfg(target_os = "linux")]
fn installed_shell_entry(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../install/linux")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "the package installs an entry named after the app id: {} ({error})",
            path.display()
        )
    })
}

#[cfg(target_os = "linux")]
fn desktop_entry_value<'a>(desktop: &'a str, key: &str) -> Option<&'a str> {
    let mut in_desktop_entry = false;
    for line in desktop.lines().map(str::trim) {
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            in_desktop_entry = section == "Desktop Entry";
            continue;
        }
        if !in_desktop_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            return Some(value.trim());
        }
    }
    None
}

#[cfg(target_os = "linux")]
#[test]
fn linux_window_identity_matches_desktop_metadata() {
    let app_id = root_viewport_builder("OccluView 3D Viewer")
        .app_id
        .expect("a Linux window must declare an app id, or nothing can match it to an entry");

    let entry = installed_shell_entry(&format!("{app_id}.desktop"));
    let window_class = desktop_entry_value(&entry, "StartupWMClass");

    assert_eq!(
        window_class,
        Some(app_id.as_str()),
        "the entry the compositor matches this window against must declare the same id"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_window_identity_matches_the_installed_appstream_entry() {
    let app_id = root_viewport_builder("OccluView 3D Viewer")
        .app_id
        .expect("a Linux window must declare an app id, or nothing can match it to an entry");

    let metainfo = installed_shell_entry(&format!("{app_id}.metainfo.xml"));
    let xml = Document::parse(&metainfo).expect("AppStream metadata is well-formed XML");

    assert!(
        xml.descendants().any(|node| {
            node.is_element()
                && node.tag_name().name() == "id"
                && node.text() == Some(app_id.as_str())
        }),
        "the catalogue id has to be the window's own app id"
    );
    let expected_desktop = format!("{app_id}.desktop");
    assert!(
        xml.descendants().any(|node| {
            node.is_element()
                && node.tag_name().name() == "launchable"
                && node.attribute("type") == Some("desktop-id")
                && node.text() == Some(expected_desktop.as_str())
        }),
        "the entry has to launch the desktop file that carries that id"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_appstream_newest_release_matches_the_package_version() {
    let metainfo = installed_shell_entry("ai.occlutrace.OccluView.metainfo.xml");
    let xml = Document::parse(&metainfo).expect("AppStream metadata is well-formed XML");

    let newest = xml
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "release")
        .and_then(|node| node.attribute("version"))
        .expect("the metadata lists a release");
    assert_eq!(newest, env!("CARGO_PKG_VERSION"));
}
