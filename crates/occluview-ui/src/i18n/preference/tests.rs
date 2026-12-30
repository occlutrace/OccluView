//! Tests for language preference sidecar persistence and fallback.

use super::*;
use crate::i18n::tests::Fixed;

fn unique_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "occluview-i18n-test-{}-{}",
        name,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn absent_sidecar_means_auto_without_diagnostic() {
    let dir = unique_dir("absent");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, None);
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn unreadable_sidecar_falls_back_to_auto_without_quarantine() {
    let dir = unique_dir("unreadable");
    std::fs::create_dir_all(dir.join(SIDECAR_FILE))
        .expect("create a directory at the sidecar path");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::Unreadable));
    assert!(
        dir.join(SIDECAR_FILE).is_dir(),
        "unreadable sidecar must not be renamed away"
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn roundtrip_auto_and_explicit() {
    let dir = unique_dir("roundtrip");
    save(&dir, &UiLanguagePreference::Auto).expect("save auto");
    assert_eq!(load(&dir).0, UiLanguagePreference::Auto);
    save(&dir, &UiLanguagePreference::Explicit("ru")).expect("save ru");
    assert_eq!(load(&dir).0, UiLanguagePreference::Explicit("ru"));
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn malformed_and_invalid_files_fall_back_to_auto_with_diagnostic() {
    let dir = unique_dir("malformed");
    std::fs::write(dir.join(SIDECAR_FILE), b"{not json").expect("write");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::Malformed));

    std::fs::write(
        dir.join(SIDECAR_FILE),
        r#"{"version":1,"preference":"pt-PT"}"#,
    )
    .expect("write");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::InvalidValue));

    std::fs::write(
        dir.join(SIDECAR_FILE),
        r#"{"version":99,"preference":"auto"}"#,
    )
    .expect("write");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::UnsupportedVersion));
    assert!(
        dir.join(SIDECAR_FILE).is_file(),
        "unsupported version must not be renamed away"
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn wellformed_unknown_tag_stays_for_future_upgrade() {
    let dir = unique_dir("future-tag");
    let body = r#"{"version":1,"preference":"pt-PT"}"#;
    std::fs::write(dir.join(SIDECAR_FILE), body).expect("write");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::InvalidValue));
    assert_eq!(
        std::fs::read(dir.join(SIDECAR_FILE)).expect("read"),
        body.as_bytes()
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn non_canonical_tag_value_is_quarantined_with_invalid_value() {
    let dir = unique_dir("non-canonical-tag");
    let body = r#"{"version":1,"preference":"not a tag"}"#;
    std::fs::write(dir.join(SIDECAR_FILE), body).expect("write");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::InvalidValue));
    assert!(!dir.join(SIDECAR_FILE).exists());
    assert_eq!(
        std::fs::read(dir.join("ui-language-preference.json.bak")).expect("read"),
        body.as_bytes()
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn garbage_is_quarantined_even_over_stale_backup() {
    let dir = unique_dir("quarantine");
    std::fs::write(dir.join("ui-language-preference.json.bak"), b"stale").expect("write");
    std::fs::write(dir.join(SIDECAR_FILE), b"{not json").expect("write");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::Malformed));
    assert!(!dir.join(SIDECAR_FILE).exists());
    assert_eq!(
        std::fs::read(dir.join("ui-language-preference.json.bak")).expect("read"),
        b"{not json"
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[cfg(unix)]
#[test]
fn sidecar_named_pipe_falls_back_instead_of_blocking() {
    let dir = unique_dir("fifo");
    let sidecar = dir.join(SIDECAR_FILE);
    let made = std::process::Command::new("mkfifo")
        .arg(&sidecar)
        .status()
        .expect("mkfifo is available on Unix");
    assert!(made.success(), "mkfifo creates the named pipe");

    let (sender, receiver) = std::sync::mpsc::channel();
    let load_dir = dir.clone();
    std::thread::spawn(move || {
        drop(sender.send(load(&load_dir)));
    });
    let loaded = receiver
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("loading a named-pipe sidecar must not block startup");
    assert_eq!(loaded.0, UiLanguagePreference::Auto);
    assert_eq!(loaded.1, Some(SidecarDiagnostic::Unreadable));
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn save_refuses_invalid_tag_and_keeps_good_file() {
    let dir = unique_dir("refuse");
    save(&dir, &UiLanguagePreference::Explicit("de")).expect("save de");
    let before = std::fs::read(dir.join(SIDECAR_FILE)).expect("read");
    assert!(save(&dir, &UiLanguagePreference::Explicit("xx")).is_err());
    let after = std::fs::read(dir.join(SIDECAR_FILE)).expect("read");
    assert_eq!(before, after);
    assert_eq!(load(&dir).0, UiLanguagePreference::Explicit("de"));
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn explicit_unavailable_catalog_is_kept_but_renders_english() {
    // `ja` is known but not embedded: the tag survives and renders English.
    let dir = unique_dir("unavailable");
    save(&dir, &UiLanguagePreference::Explicit("ja")).expect("save ja");
    let (preference, _) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Explicit("ja"));
    assert_eq!(preference.effective_tag("de"), "ja");
    assert_eq!(UiLanguagePreference::Auto.effective_tag("de"), "de");
    let (manager, snapshot) = crate::i18n::LocaleManager::startup(Some(&dir), &Fixed(Vec::new()));
    assert_eq!(snapshot.render_tag, "en");
    assert_eq!(
        manager.tr(crate::i18n::message_id!("settings-language-label")),
        "Language"
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn save_creates_missing_state_directory() {
    let root = std::env::temp_dir().join(format!(
        "occluview-i18n-test-missing-dir-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let dir = root.join("nested");
    save(&dir, &UiLanguagePreference::Explicit("ru")).expect("save ru");
    assert_eq!(load(&dir), (UiLanguagePreference::Explicit("ru"), None));
    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn newer_preference_schema_stays_in_place() {
    let dir = unique_dir("unknown-version-schema");
    let body = r#"{"version":2,"locale":"ru"}"#;
    std::fs::write(dir.join(SIDECAR_FILE), body).expect("write");
    let (preference, diagnostic) = load(&dir);
    assert_eq!(preference, UiLanguagePreference::Auto);
    assert_eq!(diagnostic, Some(SidecarDiagnostic::UnsupportedVersion));
    assert!(
        dir.join(SIDECAR_FILE).is_file(),
        "an unknown schema version must stay in place"
    );
    drop(std::fs::remove_dir_all(&dir));
}
