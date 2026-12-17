use super::OpenDialogs;

#[test]
fn every_dialog_on_its_own_holds_escape_back() {
    for index in 0..OpenDialogs::none_open().terms().len() {
        let dialogs = OpenDialogs::with_term(index);
        let (name, _) = dialogs.terms()[index];
        assert!(
            dialogs.any(),
            "{name} alone must still count as a dialog in front"
        );
    }
}

#[test]
fn nothing_open_lets_escape_through_to_the_tool() {
    assert!(!OpenDialogs::none_open().any());
}
