use super::*;

#[test]
fn failed_persistence_stays_pending_until_the_retry_deadline() {
    let now = Instant::now();
    let mut persistence = SettingsPersistence::default();
    persistence.mark_dirty();

    assert!(persistence.should_attempt(now));
    persistence.record_failure(now, "read-only filesystem".to_string());
    assert!(persistence.is_dirty());
    assert!(!persistence.should_attempt(now + Duration::from_secs(1)));
    assert!(persistence.should_attempt(now + SETTINGS_RETRY_DELAY));

    persistence.record_success();
    assert!(!persistence.is_dirty());
    assert!(persistence.error().is_none());
}

#[test]
fn saving_replaces_the_complete_document_without_a_torn_temp_file() -> Result<()> {
    let root = std::env::temp_dir().join(format!(
        "occluview-settings-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    std::fs::create_dir_all(&root)?;
    let path = root.join("settings.json");
    std::fs::write(&path, b"old")?;

    let mut settings = Settings {
        last_export_dir: Some("/case/exports".to_string()),
        ..Settings::default()
    };
    settings.remember_export_dir = true;
    settings.save_to(&path)?;

    let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    assert_eq!(stored["remember_export_dir"], true);
    assert_eq!(stored["last_export_dir"], "/case/exports");
    assert!(!path.with_extension("json.tmp").exists());

    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn obsolete_preferences_are_removed_when_the_document_is_rewritten() -> Result<()> {
    let legacy = br#"{
            "schema_version": 1,
            "reset_camera_on_open": false,
            "default_export_format": "Stl",
            "fallback_export_format": "Stl",
            "keep_source_export_format": false,
            "remember_export_dir": false,
            "last_export_dir": null,
            "update_check_on_start": true,
            "recent_files_limit": 20
        }"#;
    let settings: Settings = serde_json::from_slice(legacy)?;
    let rewritten = serde_json::to_value(settings)?;

    assert!(rewritten.get("default_export_format").is_none());
    assert!(rewritten.get("fallback_export_format").is_none());
    assert!(rewritten.get("keep_source_export_format").is_none());
    assert!(rewritten.get("schema_version").is_none());
    assert!(rewritten.get("reset_camera_on_open").is_none());
    assert!(rewritten.get("recent_files_limit").is_none());
    Ok(())
}

#[test]
#[allow(
    clippy::float_cmp,
    reason = "These persisted catalog values are exactly representable."
)]
fn legacy_sculpt_defaults_migrate_to_catalog_defaults() -> Result<()> {
    let settings = Settings::from_json_slice(
        br#"{"remember_sculpt_brush":true,"sculpt_size":40.0,"sculpt_intensity":50.0}"#,
    )?;

    assert_eq!(settings.sculpt_radii_mm, default_sculpt_radii_mm());
    assert_eq!(settings.sculpt_strengths, default_sculpt_strengths());

    let stored = serde_json::to_value(settings)?;
    assert!(stored.get("sculpt_size").is_none());
    assert!(stored.get("sculpt_intensity").is_none());
    Ok(())
}

#[test]
#[allow(
    clippy::float_cmp,
    reason = "These migrated settings are exactly representable catalog values."
)]
fn authored_legacy_sculpt_settings_migrate_and_explicit_new_preferences_win() -> Result<()> {
    let migrated = Settings::from_json_slice(br#"{"sculpt_size":80.0,"sculpt_intensity":70.0}"#)?;
    assert_eq!(migrated.sculpt_radii_mm, [4.0, 2.5, 2.0]);
    assert_eq!(migrated.sculpt_strengths, [0.7, 0.7]);

    let explicit = Settings::from_json_slice(
        br#"{
                "sculpt_size":80.0,
                "sculpt_intensity":70.0,
                "sculpt_radii_mm":[0.75,0.5,0.5],
                "sculpt_strengths":[0.35,0.15]
            }"#,
    )?;
    assert_eq!(explicit.sculpt_radii_mm, default_sculpt_radii_mm());
    assert_eq!(explicit.sculpt_strengths, default_sculpt_strengths());
    Ok(())
}

#[test]
fn documents_with_obsolete_export_format_fields_load() -> Result<()> {
    for legacy in [
        r#"{"default_export_format":"Auto"}"#,
        r#"{"default_export_format":"Stl"}"#,
        r#"{"fallback_export_format":"Obj"}"#,
        r#"{"keep_source_export_format":false}"#,
    ] {
        let settings: Settings = serde_json::from_str(legacy)?;
        assert_eq!(
            settings.remember_export_dir,
            Settings::default().remember_export_dir,
            "the rest of the document must read as its default: {legacy}"
        );
    }
    Ok(())
}

#[test]
fn pixel_scroll_behavior_defaults_for_older_settings_and_round_trips() -> Result<()> {
    let mut settings: Settings = serde_json::from_str(r#"{"zoom_sensitivity":1.0}"#)?;
    assert_eq!(settings.scroll_behavior, ScrollBehavior::Pan);

    settings.scroll_behavior = ScrollBehavior::Zoom;
    let saved = serde_json::to_vec(&settings)?;
    let loaded: Settings = serde_json::from_slice(&saved)?;
    assert_eq!(loaded.scroll_behavior, ScrollBehavior::Zoom);
    Ok(())
}

#[test]
fn sculpt_selection_round_trips_and_invalid_values_fall_back_safely() -> Result<()> {
    let settings = Settings {
        last_sculpt_tool: crate::sculpt::tool::SculptToolKind::Smooth,
        last_sculpt_tip: crate::sculpt::tool::SculptTip::Cylinder,
        sculpt_radius_share: Some(0.123_456_7),
        ..Settings::default()
    };
    let encoded = serde_json::to_vec(&settings)?;
    let loaded: Settings = serde_json::from_slice(&encoded)?;
    assert_eq!(
        loaded.last_sculpt_tool,
        crate::sculpt::tool::SculptToolKind::Smooth
    );
    assert_eq!(
        loaded.last_sculpt_tip,
        crate::sculpt::tool::SculptTip::Cylinder
    );
    assert_eq!(
        loaded.sculpt_radius_share.map(f32::to_bits),
        Some(0.123_456_7_f32.to_bits())
    );

    let invalid = Settings::from_json_slice(
        br#"{"last_sculpt_tool":"pull","last_sculpt_tip":17,"sculpt_radius_share":"large"}"#,
    )?;
    assert_eq!(
        invalid.last_sculpt_tool,
        crate::sculpt::tool::SculptToolKind::AddRemove
    );
    assert_eq!(
        invalid.last_sculpt_tip,
        crate::sculpt::tool::SculptTip::Ball
    );
    assert_eq!(invalid.sculpt_radius_share, None);
    Ok(())
}

#[test]
fn enabling_folder_memory_captures_the_current_session_folder() {
    let mut settings = Settings::default();
    settings.set_remember_export_dir(true, Some(Path::new("/case/exports")));

    assert!(settings.remember_export_dir);
    assert_eq!(settings.last_export_dir.as_deref(), Some("/case/exports"));

    settings.set_remember_export_dir(false, Some(Path::new("/case/exports")));
    assert!(!settings.remember_export_dir);
    assert!(settings.last_export_dir.is_none());
}

#[cfg(unix)]
#[test]
fn saving_does_not_write_through_a_symlinked_temp_file() -> Result<()> {
    let root =
        std::env::temp_dir().join(format!("occluview-settings-symlink-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    std::fs::create_dir_all(&root)?;
    let path = root.join("settings.json");
    let victim = root.join("victim.txt");
    std::fs::write(&victim, "keep me")?;
    std::os::unix::fs::symlink(&victim, path.with_extension("json.tmp"))?;

    Settings::default().save_to(&path)?;

    assert_eq!(std::fs::read_to_string(&victim)?, "keep me");
    assert!(!std::fs::symlink_metadata(&path)?.file_type().is_symlink());
    std::fs::remove_dir_all(&root)?;
    Ok(())
}

#[test]
fn overflowing_float_does_not_poison_saved_settings() -> Result<()> {
    let loaded = Settings::from_json_slice(br#"{"orbit_sensitivity":1e40}"#);
    let Ok(settings) = loaded else {
        return Ok(());
    };
    let saved = serde_json::to_vec(&settings)?;
    let saved_text = String::from_utf8_lossy(&saved);
    assert!(
        Settings::from_json_slice(&saved).is_ok(),
        "a settings document accepted by load must survive save; saved: {saved_text}"
    );
    Ok(())
}
