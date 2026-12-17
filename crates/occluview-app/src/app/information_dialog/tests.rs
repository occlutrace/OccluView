use super::InformationDialog;

#[test]
fn information_dialog_has_exactly_one_active_surface() {
    assert!(!InformationDialog::None.is_open());
    assert!(InformationDialog::About.is_open());
    assert!(InformationDialog::ThirdPartyNotices.is_open());
    assert!(InformationDialog::KeyboardMouse.is_open());
}
