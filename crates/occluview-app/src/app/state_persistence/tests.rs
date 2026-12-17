use super::*;

#[test]
fn recent_scenes_accumulate_without_touching_disk() {
    let mut persistence = PersistenceState::for_tests();

    assert!(persistence.recent_files.is_empty());
    persistence.push_recent_paths(&[PathBuf::from("/tmp/a.stl")]);
    assert!(!persistence.recent_files.is_empty());
}

#[test]
fn explicit_clear_enables_replacement_of_unknown_recent_storage() {
    let mut recent_files = RecentFiles::new(10);
    let mut may_write_recent = false;

    mark_recent_files_cleared(&mut recent_files, &mut may_write_recent);

    assert!(recent_files.is_empty());
    assert!(may_write_recent);
}

#[test]
fn brush_preferences_wait_for_the_last_slider_change_before_saving() {
    let ctx = egui::Context::default();
    let key = SceneKey::INITIAL;
    let mut persistence = PersistenceState::for_tests();
    persistence.sync_sculpt_preferences(&ctx, key);
    let Some(aged_timestamp) = Instant::now().checked_sub(Duration::from_secs(2)) else {
        panic!("test clock cannot represent the settling interval");
    };
    persistence.sculpt_settings_last_change_at = Some(aged_timestamp);
    overlay::set_sculpt_radius_share(&ctx, key, 0.5);
    persistence.sync_sculpt_preferences(&ctx, key);
    persistence.sync_sculpt_preferences(&ctx, key);
    assert!(
        !persistence
            .settings_persistence
            .should_attempt(Instant::now()),
        "the last brush change has not settled yet"
    );
    let Some(aged_timestamp) = Instant::now().checked_sub(Duration::from_secs(2)) else {
        panic!("test clock cannot represent the settling interval");
    };
    persistence.sculpt_settings_last_change_at = Some(aged_timestamp);
    persistence.sync_sculpt_preferences(&ctx, key);
    assert!(
        persistence
            .settings_persistence
            .should_attempt(Instant::now()),
        "a settled change must become saveable"
    );
}

#[test]
fn brush_preferences_flush_a_first_change_on_window_close() {
    let ctx = egui::Context::default();
    let key = SceneKey::INITIAL;
    let mut persistence = PersistenceState::for_tests();
    let mut input = egui::RawInput::default();
    let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) else {
        panic!("root viewport missing");
    };
    viewport.events.push(egui::ViewportEvent::Close);
    ctx.run_ui(input, |_ui| {
        overlay::set_sculpt_radius_share(&ctx, key, 0.5);
        persistence.sync_sculpt_preferences(&ctx, key);
    })
    .drop_without_applying_deltas();
    assert!(
        persistence
            .settings_persistence
            .should_attempt(Instant::now()),
        "closing must flush even the first brush change"
    );
}

#[test]
fn sculpt_sync_persists_the_exact_shared_radius_and_active_tip() {
    let ctx = egui::Context::default();
    let share = 0.123_456_7_f32;
    overlay::set_sculpt_tip(&ctx, SceneKey::INITIAL, SculptTip::Cylinder);
    overlay::set_sculpt_radius_share(&ctx, SceneKey::INITIAL, share);
    let mut persistence = PersistenceState::for_tests();

    persistence.sync_sculpt_preferences(&ctx, SceneKey::INITIAL);

    assert_eq!(persistence.settings.last_sculpt_tip, SculptTip::Cylinder);
    assert_eq!(
        persistence.settings.sculpt_radius_share.map(f32::to_bits),
        Some(share.to_bits()),
        "saved share must not pass through another tip's millimetre step grid"
    );
    let expected_radii = [
        overlay::sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Ball),
        overlay::sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Knife),
        overlay::sculpt_radius_mm(&ctx, SceneKey::INITIAL, SculptTip::Cylinder),
    ];
    assert_eq!(
        persistence.settings.sculpt_radii_mm.map(f32::to_bits),
        expected_radii.map(f32::to_bits)
    );
}

#[test]
fn read_only_recent_history_ignores_pushed_paths() {
    let mut persistence = PersistenceState::for_tests();
    persistence.recent_files_writable = false;

    persistence.push_recent_paths(&[PathBuf::from("/tmp/a.stl")]);

    assert!(persistence.recent_files.is_empty());
}

#[test]
fn switching_scenes_keeps_the_shared_sculpt_brush_preference() {
    let ctx = egui::Context::default();
    let first = SceneKey::INITIAL;
    let second = SceneKey::from_raw_for_test(2, 2).expect("second scene key");
    let mut persistence = PersistenceState::for_tests();

    persistence.sync_active_sculpt_preferences(&ctx, first);
    overlay::set_sculpt_tip(&ctx, first, SculptTip::Knife);
    overlay::set_sculpt_radius_share(&ctx, first, 0.25);
    persistence.sync_active_sculpt_preferences(&ctx, first);
    assert_eq!(persistence.settings.last_sculpt_tip, SculptTip::Knife);

    overlay::set_sculpt_tip(&ctx, second, SculptTip::Ball);
    overlay::set_sculpt_radius_share(&ctx, second, 0.5);
    persistence.sync_active_sculpt_preferences(&ctx, second);
    assert_eq!(
        persistence.settings.last_sculpt_tip,
        SculptTip::Knife,
        "a stale inactive scene must not overwrite the shared preference"
    );
    assert_eq!(overlay::sculpt_tip(&ctx, second), SculptTip::Knife);
    assert_eq!(
        overlay::sculpt_radius_share(&ctx, second).to_bits(),
        0.25f32.to_bits()
    );

    overlay::set_sculpt_tip(&ctx, second, SculptTip::Cylinder);
    persistence.sync_active_sculpt_preferences(&ctx, second);
    persistence.sync_active_sculpt_preferences(&ctx, first);
    assert_eq!(persistence.settings.last_sculpt_tip, SculptTip::Cylinder);
    assert_eq!(overlay::sculpt_tip(&ctx, first), SculptTip::Cylinder);
}
