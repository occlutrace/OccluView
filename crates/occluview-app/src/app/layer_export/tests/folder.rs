use std::path::Path;

use crate::app::app_test_support::test_app;

#[test]
fn a_batch_export_folder_is_remembered_when_the_setting_is_on() {
    let mut app = test_app("batch-export-folder");
    let mut scene = app.active_context().expect("live test scene");
    scene.persistence.settings.remember_export_dir = true;

    scene.remember_export_folder(Path::new("/case/exports"));

    assert_eq!(
        scene.persistence.settings.last_export_dir.as_deref(),
        Some("/case/exports"),
        "a batch export folder must be persisted when the setting is on"
    );
}

#[test]
fn a_batch_export_folder_stays_out_of_settings_when_the_setting_is_off() {
    let mut app = test_app("batch-export-folder-off");
    let mut scene = app.active_context().expect("live test scene");
    scene.persistence.settings.remember_export_dir = false;

    scene.remember_export_folder(Path::new("/case/exports"));

    assert_eq!(
        scene.persistence.last_export_dir.as_deref(),
        Some(Path::new("/case/exports")),
        "the current session still offers the folder"
    );
    assert!(
        scene.persistence.settings.last_export_dir.is_none(),
        "an off switch must keep the export folder out of the settings file"
    );
}
